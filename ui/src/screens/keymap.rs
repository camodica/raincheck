//! Keymap screen, key picker, write and reset modals. Workstream C owns
//! this file. Design: `Keymap.dc.html`, `KeyPicker.dc.html`,
//! `WriteConfirm.dc.html`, `ResetConfirm.dc.html`.

use crate::components::icons::{Icon, Svg};
use crate::components::keyboard::{KbMode, Keyboard};
use crate::components::primitives::{Alert, AlertTone, Checkbox, ModalShell, Segmented};
use crate::state::{use_app, AppState, Modal};
use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use raincheck_core::keycode::{picker_catalog, PickerCategory, PickerEntry};
use raincheck_core::layout::{self, KeyDef};
use raincheck_core::{
    ConnectionStatus, KeyAction, Keycode, PendingChange, QueuedChange, RcError, Snapshot,
};

// ---------------------------------------------------------------------------
// Copy and small helpers
// ---------------------------------------------------------------------------

const TITLES: [(&str, &str); 4] = [
    (
        "Base layer",
        "What each key types normally. Blue labels show what it does with Fn.",
    ),
    (
        "Fn layer",
        "What each key does while you hold Fn. Faded keys do nothing.",
    ),
    (
        "Layer 3",
        "Unused. It copies the base layer until you give a key a layer switch.",
    ),
    (
        "Layer 4",
        "Unused. It copies the base layer until you give a key a layer switch.",
    ),
];

fn layer_name(layer: u8) -> &'static str {
    TITLES.get(layer as usize).map(|t| t.0).unwrap_or("Layer")
}

/// Long descriptions for the factory Fn labels printed in the layout table.
fn fn_long(label: &str) -> String {
    match label {
        "BT 1" => "Bluetooth device 1 (hold to pair)",
        "BT 2" => "Bluetooth device 2 (hold to pair)",
        "BT 3" => "Bluetooth device 3 (hold to pair)",
        "Mode" => "Cycle wired / 2.4 GHz / Bluetooth",
        "Low lag" => "Ultra-low latency on/off",
        "Mac/Win" => "Switch Mac / Windows layout (hold 3 s)",
        "Battery" => "Show battery level (hold)",
        "Win lock" => "Lock the Windows key",
        "Light" => "Lighting on/off",
        "Effect" => "Next lighting effect",
        "Color" => "Next static color",
        "Bright +" => "Brighter",
        "Bright −" => "Dimmer",
        "Slower" => "Slower effect",
        "Faster" => "Faster effect",
        "Sat +" => "More saturation",
        "Sat −" => "Less saturation",
        "?" => "Wobkey function, not identified yet",
        other => return other.to_string(),
    }
    .to_string()
}

fn plural(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}

/// Short keycap label, never empty (so chips and tiles always say something).
fn short(code: Keycode) -> String {
    let s = code.short_label();
    if !s.is_empty() {
        return s;
    }
    match code.decode() {
        KeyAction::NoOp => "None".into(),
        KeyAction::Firmware => "Wobkey".into(),
        _ => format!("0x{:04X}", code.0),
    }
}

/// "Will type Esc after you write" style sentence for a pending change.
fn after_write(code: Keycode) -> String {
    match code.decode() {
        KeyAction::Basic(_) | KeyAction::Modded { .. } => {
            format!("Will type {} after you write", short(code))
        }
        KeyAction::NoOp => "Will do nothing after you write".into(),
        KeyAction::Transparent => "Will copy the layer below after you write".into(),
        _ => format!("Will be “{}” after you write", code.long_label()),
    }
}

/// The last queued key change for (layer, key), if any.
fn pending_for(changes: &[QueuedChange], layer: u8, key_id: &str) -> Option<(u64, Keycode)> {
    changes.iter().rev().find_map(|c| match &c.change {
        PendingChange::SetKey {
            layer: l,
            key_id: k,
            to,
            ..
        } if *l == layer && k == key_id => Some((c.id, *to)),
        _ => None,
    })
}

/// What the board has for a key now (factory default if nothing was read).
fn base_code(snap: &Option<Snapshot>, layer: u8, kd: &KeyDef) -> Keycode {
    snap.as_ref()
        .and_then(|s| s.keymap.get_key(layer as usize, kd.id))
        .unwrap_or(if layer == 1 {
            Keycode::TRANSPARENT
        } else {
            kd.default_code
        })
}

/// Snapshot with the queue applied, for one key.
fn working_code(
    snap: &Option<Snapshot>,
    changes: &[QueuedChange],
    layer: u8,
    kd: &KeyDef,
) -> Keycode {
    pending_for(changes, layer, kd.id)
        .map(|(_, c)| c)
        .unwrap_or_else(|| base_code(snap, layer, kd))
}

/// Fn-layer label to show instead of the printed Wobkey one. We keep the
/// factory label for firmware, vendor and lighting codes (it reads better
/// than a decoded name) and show anything the person mapped themselves.
///
/// The real board's Fn layer repeats the base key on most keys (Fn + Q is
/// Q) instead of using KC_TRNS, so a Fn code equal to the base code is
/// treated like transparent: no label.
fn fn_override(code: Keycode, base: Keycode, pending: bool, printed: bool) -> Option<String> {
    if code == base && !pending {
        return None;
    }
    match code.decode() {
        KeyAction::Transparent | KeyAction::NoOp if pending => Some(String::new()),
        KeyAction::Vendor(_) if !printed => Some(short(code)),
        KeyAction::Basic(_)
        | KeyAction::Modded { .. }
        | KeyAction::Macro(_)
        | KeyAction::Layer { .. }
        | KeyAction::Media(_) => Some(short(code)),
        _ if pending => Some(short(code)),
        _ => None,
    }
}

fn is_writable(app: &AppState) -> Result<(), &'static str> {
    let st = app.status.get();
    if !st.is_connected() {
        Err("Plug in to write")
    } else if matches!(st, ConnectionStatus::Dongle(_)) {
        Err("Plug in the USB cable to write. 2.4 GHz is read-only.")
    } else if app.settings.get().safe_mode {
        Err("Safe mode is on. Turn it off in Settings to write.")
    } else if !st.can_write() {
        Err("Raincheck can't write to this keyboard.")
    } else {
        Ok(())
    }
}

fn change_text(c: &PendingChange) -> (String, String) {
    match c {
        PendingChange::SetKey {
            layer, key_id, to, ..
        } => {
            let name = layout::key(key_id).map(|k| k.name).unwrap_or(key_id);
            let name = match layer {
                0 => name.to_string(),
                1 => format!("Fn + {name}"),
                l => format!("{name} (layer {})", l + 1),
            };
            (name, short(*to))
        }
        PendingChange::SetMacros { to, .. } => {
            let n = to.iter().filter(|m| !m.steps.is_empty()).count();
            ("Macros".into(), plural(n, "macro"))
        }
    }
}

/// Plain-language copy for a failed write. `landed` changes made it onto
/// the keyboard before the failure; `left` are still queued.
fn write_error(e: &RcError, landed: usize, left: usize) -> String {
    let kept = if left == 1 {
        "The change that didn't land is still queued".to_string()
    } else {
        format!("The {left} changes that didn't land are still queued")
    };
    let done = if landed > 0 {
        format!("{} written first. ", plural(landed, "change"))
    } else {
        String::new()
    };
    match e {
        RcError::NotConnected => format!(
            "The keyboard was unplugged during the write. {done}{kept}, so plug it back in and write again."
        ),
        RcError::Timeout => format!(
            "The keyboard stopped answering. {done}{kept}, so you can try again."
        ),
        RcError::VerifyFailed(ids) => format!(
            "{done}{} didn't stick on the keyboard. {kept}, so you can try again.",
            plural(ids.len(), "change")
        ),
        RcError::Conflict => "The keyboard changed since you made these edits, so nothing was written. Discard them or check the keymap and edit again.".into(),
        RcError::BackupFailed(why) => format!("Couldn't save the backup, so nothing was written. {why}"),
        other => {
            if landed > 0 {
                format!("{other} {done}{kept}.")
            } else {
                other.to_string()
            }
        }
    }
}

fn reset_icon(size: u32) -> impl IntoView {
    let s = size.to_string();
    view! {
        <svg aria-hidden="true" width=s.clone() height=s viewBox="0 0 24 24" fill="none" stroke="currentColor"
            stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
            <path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5"/>
        </svg>
    }
}

fn set_queue(app: AppState, res: raincheck_core::RcResult<raincheck_core::QueueView>) {
    match res {
        Ok(q) => app.queue.set(q),
        Err(e) => app.error(&e),
    }
}

// ---------------------------------------------------------------------------
// Keymap screen
// ---------------------------------------------------------------------------

#[component]
pub fn KeymapScreen() -> impl IntoView {
    let app = use_app();
    let tab = RwSignal::new(app.layer.get_untracked() as usize);
    Effect::new(move |_| {
        let t = tab.get() as u8;
        if app.layer.get_untracked() != t {
            app.layer.set(t);
        }
    });
    // Keep the tabs in step when something else switches layer (the
    // changes list jumps to the layer of the change you click).
    Effect::new(move |_| {
        let l = app.layer.get() as usize;
        if tab.get_untracked() != l {
            tab.set(l);
        }
    });

    let offline = Signal::derive(move || !app.status.get().is_connected());
    let mode = Signal::derive(move || match app.layer.get() {
        0 => KbMode::Both,
        1 => KbMode::Fn,
        _ => KbMode::Base,
    });
    let changed = Signal::derive(move || {
        let l = app.layer.get();
        let mut v: Vec<String> = app
            .queue
            .get()
            .changes
            .iter()
            .filter_map(|c| match &c.change {
                PendingChange::SetKey { layer, key_id, .. } if *layer == l => Some(key_id.clone()),
                _ => None,
            })
            .collect();
        v.sort();
        v.dedup();
        v
    });
    // Remapped keys show their new label instead of the printed one.
    let labels = Signal::derive(move || {
        let l = app.layer.get();
        if l == 1 {
            return vec![];
        }
        let snap = app.snapshot.get();
        let q = app.queue.get();
        layout::KEYS
            .iter()
            .filter_map(|k| {
                let w = working_code(&snap, &q.changes, l, k);
                let skip = w == k.default_code
                    || matches!(w.decode(), KeyAction::Transparent | KeyAction::Firmware);
                (!skip).then(|| (k.id, short(w)))
            })
            .collect::<Vec<_>>()
    });
    // Fn-layer labels: the printed Wobkey ones, unless remapped.
    let fn_labels = Signal::derive(move || {
        if app.layer.get() > 1 {
            return vec![];
        }
        let snap = app.snapshot.get();
        let q = app.queue.get();
        layout::KEYS
            .iter()
            .filter_map(|k| {
                let pending = pending_for(&q.changes, 1, k.id).is_some();
                let w = working_code(&snap, &q.changes, 1, k);
                let base = working_code(&snap, &q.changes, 0, k);
                fn_override(w, base, pending, k.fn_label.is_some()).map(|s| (k.id, s))
            })
            .collect::<Vec<_>>()
    });

    let n_changes = move || app.queue.get().changes.len();
    let show_offline = move || offline.get() && n_changes() != 0;

    view! {
        <main class="glass-1 panel-main km-main">
            <Show when=show_offline>
                <Alert tone=AlertTone::Caution>
                    <strong>"Keyboard unplugged."</strong>
                    <span>{move || if n_changes() == 1 {
                        "Your change is kept on this PC. Plug the cable back in to write it."
                    } else {
                        "Your changes are kept on this PC. Plug the cable back in to write them."
                    }}</span>
                </Alert>
            </Show>
            <div class="screen-head">
                <div>
                    <h1 class="t-display">{move || TITLES[app.layer.get() as usize % 4].0}</h1>
                    <p class="t-body">{move || TITLES[app.layer.get() as usize % 4].1}</p>
                </div>
                <Segmented options=vec!["Base", "Fn layer", "Layer 3", "Layer 4"] value=tab label="Layer"/>
            </div>
            <div class="km-board" class:km-board--offline=move || offline.get()>
                <Keyboard mode=mode u=46.0 selected=app.selected_key changed=changed
                    labels=labels fn_labels=fn_labels
                    on_pick=Callback::new(move |id| app.selected_key.set(Some(id)))/>
            </div>
            <div class="km-foot">
                <span>"Click a key to change it. Changes stay on this PC until you write them."</span>
                <span class="km-legend"><span class="km-legend__dot"></span>"Changed, not written"</span>
            </div>
        </main>
        <aside class="km-side">
            <SelectedKeyPanel fn_labels=fn_labels/>
            <ChangesPanel/>
        </aside>
    }
}

#[component]
fn SelectedKeyPanel(fn_labels: Signal<Vec<(&'static str, String)>>) -> impl IntoView {
    let app = use_app();
    let sel = move || app.selected_key.get().and_then(layout::key);

    let rows = move || {
        let kd = sel()?;
        let l = app.layer.get();
        let snap = app.snapshot.get();
        let base = base_code(&snap, l, kd);
        let fn_text = move || {
            fn_labels
                .get()
                .into_iter()
                .find(|(id, _)| *id == kd.id)
                .map(|(_, s)| s)
                .or_else(|| kd.fn_label.map(String::from))
                .filter(|s| !s.is_empty())
                .map(|s| fn_long(&s))
                .unwrap_or_else(|| "Nothing".into())
        };
        let (first_label, first_val) = match l {
            0 => ("Types", base.long_label()),
            1 => {
                let v = match base.decode() {
                    KeyAction::Transparent | KeyAction::Firmware | KeyAction::Vendor(_) => kd
                        .fn_label
                        .map(fn_long)
                        .unwrap_or_else(|| base.long_label()),
                    _ => base.long_label(),
                };
                ("With Fn", v)
            }
            _ => ("On this layer", base.long_label()),
        };
        Some(view! {
            <div class="km-facts">
                <div class="km-fact"><span>{first_label}</span><strong>{first_val}</strong></div>
                {(l == 0).then(|| view! {
                    <div class="km-fact"><span>"With Fn"</span><strong>{fn_text}</strong></div>
                })}
            </div>
        })
    };

    let pending = move || {
        let kd = sel()?;
        pending_for(&app.queue.get().changes, app.layer.get(), kd.id)
    };

    // Reset: base layer goes back to the factory code; other layers can
    // only undo a pending edit (we don't know their factory contents).
    let reset_target = move || -> Option<ResetAction> {
        let kd = sel()?;
        let l = app.layer.get();
        let q = app.queue.get();
        if l == 0 {
            let w = working_code(&app.snapshot.get(), &q.changes, 0, kd);
            (w != kd.default_code).then_some(ResetAction::Set(kd.default_code))
        } else {
            pending_for(&q.changes, l, kd.id).map(|(id, _)| ResetAction::Undo(id))
        }
    };

    let on_reset = move |_| {
        let (Some(kd), Some(action)) = (sel(), reset_target()) else {
            return;
        };
        let l = app.layer.get_untracked();
        spawn_local(async move {
            let b = app.backend();
            let res = match action {
                ResetAction::Set(code) => b.queue_set_key(l, kd.id, code).await,
                ResetAction::Undo(id) => b.queue_undo(id).await,
            };
            set_queue(app, res);
        });
    };

    let on_change = move |_| {
        if let Some(kd) = sel() {
            app.modal.set(Some(Modal::KeyPicker {
                layer: app.layer.get_untracked(),
                key_id: kd.id,
            }));
        }
    };

    view! {
        <section class="glass-2 km-card" aria-label="Selected key">
            <div class="t-label">"Selected key"</div>
            <div class="t-title">{move || sel().map(|k| k.name).unwrap_or("No key selected")}</div>
            {move || match sel() {
                None => view! { <p class="t-small">"Click a key on the keyboard to see what it does."</p> }.into_any(),
                Some(_) => rows().into_any(),
            }}
            {move || pending().map(|(_, to)| view! { <div class="km-note">{after_write(to)}</div> })}
            <button type="button" class="btn btn--primary btn--block" disabled=move || sel().is_none()
                on:click=on_change>"Change this key"</button>
            <button type="button" class="btn btn--block km-btn-soft"
                disabled=move || reset_target().is_none()
                title=move || if app.layer.get() == 0 { "Back to the Wobkey default" } else { "Undo the change to this key" }
                on:click=on_reset>
                {reset_icon(16)}
                {move || format!("Reset {}", sel().map(|k| k.name).unwrap_or("key"))}
            </button>
        </section>
    }
}

#[derive(Clone, Copy)]
enum ResetAction {
    Set(Keycode),
    Undo(u64),
}

#[component]
fn ChangesPanel() -> impl IntoView {
    let app = use_app();
    let changes = move || app.queue.get().changes;
    let blocked = Signal::derive(move || is_writable(&app).err());

    let undo = move |id: u64| {
        spawn_local(async move {
            let res = app.backend().queue_undo(id).await;
            set_queue(app, res);
        })
    };
    let discard = move |_| {
        spawn_local(async move {
            let res = app.backend().queue_discard().await;
            set_queue(app, res);
        })
    };

    view! {
        <section class="glass-2 km-card km-changes" aria-label="Changes to write">
            <div class="km-changes__head">
                <span class="t-label">"Changes to write"</span>
                <span class="km-count">{move || changes().len()}</span>
            </div>
            <div class="km-changes__list">
                <For each=changes key=|c| c.id let:c>
                    {
                        let (name, to) = change_text(&c.change);
                        let id = c.id;
                        let key_id = match &c.change {
                            PendingChange::SetKey { key_id, layer, .. } => layout::key(key_id).map(|k| (k.id, *layer)),
                            _ => None,
                        };
                        view! {
                            <div class="km-change">
                                <button type="button" class="km-change__name" title="Show this key"
                                    on:click=move |_| if let Some((k, l)) = key_id {
                                        app.selected_key.set(Some(k));
                                        app.layer.set(l);
                                    }>{name}</button>
                                <span class="km-change__arrow">"→"</span>
                                <span class="chip">{to}</span>
                                <span class="grow"></span>
                                <button type="button" class="icon-btn icon-btn--sm km-change__undo"
                                    aria-label="Undo this change" title="Undo this change"
                                    on:click=move |_| undo(id)>{reset_icon(16)}</button>
                            </div>
                        }
                    }
                </For>
                <Show when=move || changes().is_empty()>
                    <p class="t-small km-empty">"Nothing to write yet. Changes you make show up here."</p>
                </Show>
            </div>
            <button type="button" class="btn btn--primary btn--block"
                disabled=move || blocked.get().is_some() || changes().is_empty()
                aria-describedby="km-write-why"
                on:click=move |_| app.modal.set(Some(Modal::WriteConfirm))>
                <Svg icon=Icon::Write size=16/>"Write to keyboard"
            </button>
            {move || blocked.get().filter(|_| !changes().is_empty()).map(|why| view! {
                <span id="km-write-why" class="km-why">{why}</span>
            })}
            <button type="button" class="btn btn--quiet btn--block km-discard"
                disabled=move || changes().is_empty() on:click=discard>"Discard changes"</button>
        </section>
    }
}

// ---------------------------------------------------------------------------
// Key picker
// ---------------------------------------------------------------------------

/// HID usage for a `KeyboardEvent.code`, for "press the key you want".
fn hid_from_code(code: &str) -> Option<u8> {
    if let Some(c) = code.strip_prefix("Key") {
        let b = c.as_bytes();
        if b.len() == 1 && b[0].is_ascii_uppercase() {
            return Some(0x04 + (b[0] - b'A'));
        }
    }
    if let Some(d) = code.strip_prefix("Digit") {
        return match d {
            "0" => Some(0x27),
            _ => d
                .parse::<u8>()
                .ok()
                .filter(|n| (1..=9).contains(n))
                .map(|n| 0x1E + n - 1),
        };
    }
    if let Some(f) = code.strip_prefix('F') {
        if let Ok(n) = f.parse::<u8>() {
            return match n {
                1..=12 => Some(0x3A + n - 1),
                13..=24 => Some(0x68 + n - 13),
                _ => None,
            };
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
        "NumLock" => 0x53,
        "ContextMenu" => 0x65,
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

/// The picker catalog, with macro tiles described by their names.
fn catalog_for(snap: &Option<Snapshot>) -> Vec<PickerEntry> {
    let mut cat: Vec<PickerEntry> = picker_catalog()
        .into_iter()
        .filter(|e| !e.code.is_dangerous())
        .collect();
    if let Some(s) = snap {
        for e in cat.iter_mut() {
            if let KeyAction::Macro(n) = e.code.decode() {
                e.desc = s
                    .macros
                    .get(n as usize)
                    .filter(|m| !m.steps.is_empty())
                    .map(|m| {
                        if m.name.is_empty() {
                            "Recorded".to_string()
                        } else {
                            m.name.clone()
                        }
                    })
                    .unwrap_or_else(|| "Empty slot".into());
            }
        }
    }
    cat
}

fn entry_matches(e: &PickerEntry, q: &str) -> bool {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return true;
    }
    e.label.to_lowercase().contains(&q)
        || e.desc.to_lowercase().contains(&q)
        || format!("{:04x}", e.code.0).contains(q.trim_start_matches("0x"))
}

#[component]
pub fn KeyPicker(layer: u8, key_id: &'static str) -> impl IntoView {
    let app = use_app();
    let kd = layout::key(key_id);
    let name = kd.map(|k| k.name).unwrap_or(key_id);
    let snap = app.snapshot.get_untracked();
    let current = kd
        .map(|k| working_code(&snap, &app.queue.get_untracked().changes, layer, k))
        .unwrap_or(Keycode::NO);
    let catalog = StoredValue::new(catalog_for(&snap));

    let cats: Vec<PickerCategory> = PickerCategory::ALL
        .into_iter()
        .filter(|c| catalog.with_value(|v| v.iter().any(|e| e.category == *c)))
        .collect();
    let start_cat = catalog
        .with_value(|v| v.iter().find(|e| e.code == current).map(|e| e.category))
        .unwrap_or(PickerCategory::Basic);
    let cat = RwSignal::new(start_cat);
    let query = RwSignal::new(String::new());
    let picked = RwSignal::new(current);

    let visible = Memo::new(move |_| {
        let q = query.get();
        let c = cat.get();
        catalog.with_value(|v| {
            v.iter()
                .filter(|e| {
                    if q.trim().is_empty() {
                        e.category == c
                    } else {
                        entry_matches(e, &q)
                    }
                })
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let picked_label = move || {
        let p = picked.get();
        catalog
            .with_value(|v| v.iter().find(|e| e.code == p).map(|e| e.label.clone()))
            .unwrap_or_else(|| short(p))
    };

    let close = Callback::new(move |_| app.modal.set(None));
    let apply = move || {
        let code = picked.get_untracked();
        app.modal.set(None);
        if code == current {
            return;
        }
        spawn_local(async move {
            let res = app.backend().queue_set_key(layer, key_id, code).await;
            set_queue(app, res);
        });
    };

    let pick_code = move |code: Keycode| {
        picked.set(code);
        if let Some(c) =
            catalog.with_value(|v| v.iter().find(|e| e.code == code).map(|e| e.category))
        {
            cat.set(c);
        }
        query.set(String::new());
    };

    let input_ref = NodeRef::<html::Input>::new();
    Effect::new(move |_| {
        if let Some(el) = input_ref.get() {
            let _ = el.focus();
        }
    });

    let on_key = move |ev: web_sys::KeyboardEvent| {
        let key = ev.key();
        let has_query = !query.get_untracked().is_empty();
        let printable = key.chars().count() == 1 && key != " ";
        let chord = ev.ctrl_key() || ev.meta_key() || ev.alt_key();
        if printable || chord {
            return;
        }
        if has_query {
            match key.as_str() {
                "Escape" => {
                    ev.prevent_default();
                    ev.stop_propagation();
                    query.set(String::new());
                }
                "Enter" => {
                    ev.prevent_default();
                    let v = visible.get_untracked();
                    if v.len() == 1 {
                        pick_code(v[0].code);
                    }
                }
                _ => {}
            }
            return;
        }
        if let Some(hid) = hid_from_code(&ev.code()) {
            ev.prevent_default();
            ev.stop_propagation();
            pick_code(Keycode(hid as u16));
        }
    };

    let sentence_lead = match layer {
        0 => format!("{name} will type"),
        1 => format!("Fn + {name} will do"),
        l => format!("{name} on layer {} will be", l + 1),
    };

    view! {
        <ModalShell title=format!("Change {name}") subtitle=format!("{} · pick what this key should do", layer_name(layer))
            wide=true on_close=close>
            <label class="search kp-search">
                <Svg icon=Icon::Search size=16/>
                <input type="search" node_ref=input_ref placeholder="Search, or press the key you want"
                    aria-label="Search keys" prop:value=move || query.get()
                    on:input=move |ev| query.set(event_target_value(&ev))
                    on:keydown=on_key/>
            </label>
            <div class="kp-cats" role="tablist" aria-label="Key categories">
                {cats.into_iter().map(|c| view! {
                    <button type="button" role="tab" class="kp-cat"
                        aria-selected=move || (query.get().trim().is_empty() && cat.get() == c).to_string()
                        on:click=move |_| { cat.set(c); query.set(String::new()); }>{c.label()}</button>
                }).collect_view()}
            </div>
            <div class="kp-grid" role="listbox" aria-label="Keys">
                <For each=move || visible.get() key=|e| (e.code, e.label.clone()) let:e>
                    {
                        let code = e.code;
                        view! {
                            <button type="button" class="kp-key" role="option"
                                aria-pressed=move || (picked.get() == code).to_string()
                                aria-selected=move || (picked.get() == code).to_string()
                                title=e.desc.clone()
                                on:click=move |_| picked.set(code)
                                on:dblclick=move |_| { picked.set(code); apply(); }>
                                <span class="kp-key__label">{e.label.clone()}</span>
                                <span class="kp-key__hint">{e.desc.clone()}</span>
                            </button>
                        }
                    }
                </For>
                <Show when=move || visible.get().is_empty()>
                    <p class="t-small kp-none">"No keys match. Try a shorter word, or press the key itself."</p>
                </Show>
            </div>
            <div class="kp-foot">
                <span>{sentence_lead}" "<strong>{picked_label}</strong></span>
                <span class="grow"></span>
                <button type="button" class="btn km-btn-soft" on:click=move |_| app.modal.set(None)>"Cancel"</button>
                <button type="button" class="btn btn--primary" on:click=move |_| apply()>
                    {move || format!("Use\u{a0}{}", picked_label())}
                </button>
            </div>
        </ModalShell>
    }
}

// ---------------------------------------------------------------------------
// Write and reset confirmations
// ---------------------------------------------------------------------------

/// Scrim + Glass 3 card without a header row (the confirm dialogs lead with
/// an icon tile instead). Escape and a scrim click close it unless busy.
#[component]
fn ConfirmShell(
    labelled_by: &'static str,
    #[prop(optional)] alert: bool,
    width: u32,
    busy: RwSignal<bool>,
    focus: NodeRef<html::Button>,
    children: Children,
) -> impl IntoView {
    let app = use_app();
    let close = move || {
        if !busy.get_untracked() {
            app.modal.set(None);
        }
    };
    Effect::new(move |_| {
        if let Some(el) = focus.get() {
            let _ = el.focus();
        }
    });
    view! {
        <div class="scrim" on:click=move |_| close()
            on:keydown=move |ev: web_sys::KeyboardEvent| if ev.key() == "Escape" { close() }>
            <div class="modal glass-3 cf" role=if alert { "alertdialog" } else { "dialog" } aria-modal="true"
                aria-labelledby=labelled_by style=format!("width:{width}px")
                on:click=|ev| ev.stop_propagation()>
                {children()}
            </div>
        </div>
    }
}

#[component]
pub fn WriteConfirm() -> impl IntoView {
    let app = use_app();
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let backup = RwSignal::new(app.settings.get_untracked().backup_before_write);
    let focus = NodeRef::<html::Button>::new();
    let n = move || app.queue.get().changes.len();
    let blocked = Signal::derive(move || is_writable(&app).err());

    let write = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set(None);
        let with_backup = backup.get_untracked();
        let before = app.queue.get_untracked().changes.len();
        spawn_local(async move {
            let b = app.backend();
            let res = b.write(with_backup).await;
            let left = b.queue().await.map(|q| q.changes.len()).unwrap_or(before);
            let landed = before.saturating_sub(left);
            match res {
                Ok(r) if r.failed.is_empty() => {
                    app.modal.set(None);
                    app.toast(format!("{} written", plural(r.written, "change")));
                }
                Ok(r) => {
                    error.set(Some(format!(
                        "{} written. {} didn't stick on the keyboard and {} still queued, so you can try again.",
                        plural(r.written, "change"),
                        plural(r.failed.len(), "change"),
                        if r.failed.len() == 1 { "is" } else { "are" },
                    )));
                }
                Err(e) => error.set(Some(write_error(&e, landed, left))),
            }
            busy.set(false);
            if let Ok(q) = b.queue().await {
                app.queue.set(q);
            }
            app.refresh();
        });
    };

    view! {
        <ConfirmShell labelled_by="wc-title" width=480 busy=busy focus=focus>
            <div class="cf-icon cf-icon--blue"><Svg icon=Icon::Write size=22/></div>
            <div>
                <h2 id="wc-title" class="t-title">{move || format!("Write {} to your keyboard?", plural(n(), "change"))}</h2>
                <p class="t-body cf-desc">"It takes effect straight away and stays on the keyboard, even on Bluetooth."</p>
            </div>
            <ul class="cf-list">
                <For each=move || app.queue.get().changes key=|c| c.id let:c>
                    {
                        let (name, to) = change_text(&c.change);
                        let verb = match &c.change {
                            PendingChange::SetKey { layer: 1, .. } => "now does",
                            PendingChange::SetKey { .. } => "now types",
                            PendingChange::SetMacros { .. } => "now hold",
                        };
                        view! {
                            <li class="cf-row">
                                <span class="cf-row__name">{name}</span>
                                <span class="cf-row__verb">{verb}</span>
                                <span class="chip">{to}</span>
                            </li>
                        }
                    }
                </For>
            </ul>
            <Checkbox label="Save a backup profile of the current setup first" checked=backup/>
            {move || error.get().map(|e| view! { <Alert tone=AlertTone::Danger><span>{e}</span></Alert> })}
            {move || blocked.get().filter(|_| error.get().is_none()).map(|why| view! { <Alert tone=AlertTone::Caution><span>{why}</span></Alert> })}
            <div class="modal__foot">
                <button type="button" class="btn km-btn-soft" node_ref=focus disabled=move || busy.get()
                    on:click=move |_| app.modal.set(None)>"Not yet"</button>
                <button type="button" class="btn btn--primary"
                    disabled=move || busy.get() || n() == 0 || blocked.get().is_some()
                    on:click=write>
                    {move || if busy.get() { "Writing…".to_string() } else { format!("Write {}", plural(n(), "change")) }}
                </button>
            </div>
        </ConfirmShell>
    }
}

#[component]
pub fn ResetConfirm(macros: bool) -> impl IntoView {
    let app = use_app();
    let busy = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let focus = NodeRef::<html::Button>::new();
    let blocked = Signal::derive(move || is_writable(&app).err());

    let (title, desc, action, done) = if macros {
        (
            "Clear all macros?",
            "All 16 macro slots on the keyboard are emptied. Your keymap, lighting and Bluetooth pairings aren't touched.",
            "Clear macros",
            "Macros cleared",
        )
    } else {
        (
            "Reset to Wobkey defaults?",
            "Every key on all 4 layers goes back to the factory layout. Macros, lighting and Bluetooth pairings aren't touched.",
            "Reset keymap",
            "Keymap reset to Wobkey defaults",
        )
    };

    let go = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        error.set(None);
        spawn_local(async move {
            let b = app.backend();
            let res = if macros {
                b.reset_macros().await
            } else {
                b.reset_keymap().await
            };
            busy.set(false);
            match res {
                Ok(_) => {
                    app.modal.set(None);
                    app.toast(done);
                }
                Err(e) => error.set(Some(e.to_string())),
            }
            app.refresh();
        });
    };

    view! {
        <ConfirmShell labelled_by="rc-title" alert=true width=460 busy=busy focus=focus>
            <div class="cf-icon cf-icon--red">{reset_icon(22)}</div>
            <div>
                <h2 id="rc-title" class="t-title">{title}</h2>
                <p id="rc-desc" class="t-body cf-desc">{desc}</p>
            </div>
            <div class="cf-info">"Your current setup is saved as the profile “Before reset” first, so you can load it back."</div>
            {move || error.get().map(|e| view! { <Alert tone=AlertTone::Danger><span>{e}</span></Alert> })}
            {move || blocked.get().filter(|_| error.get().is_none()).map(|why| view! { <Alert tone=AlertTone::Caution><span>{why}</span></Alert> })}
            <div class="modal__foot">
                <button type="button" class="btn km-btn-soft" node_ref=focus disabled=move || busy.get()
                    on:click=move |_| app.modal.set(None)>"Keep my setup"</button>
                <button type="button" class="btn cf-danger" disabled=move || busy.get() || blocked.get().is_some()
                    on:click=go>{move || if busy.get() { "Working…" } else { action }}</button>
            </div>
        </ConfirmShell>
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
        assert_eq!(hid_from_code("F12"), Some(0x45));
        assert_eq!(hid_from_code("Escape"), Some(0x29));
        assert_eq!(hid_from_code("CapsLock"), Some(0x39));
        assert_eq!(hid_from_code("Fn"), None);
    }
}
