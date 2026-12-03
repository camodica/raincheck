//! Fn cheat sheet. Works with no keyboard attached. Workstream D owns this
//! file. Design: `FnSheet.dc.html`.

use super::{rgb_label, working_code};
use crate::components::keyboard::{KbMode, Keyboard};
use crate::components::primitives::{Button, Filter, KeyChip, SearchBox, Variant};
use crate::state::{use_app, AppState};
use leptos::prelude::*;
use leptos::task::spawn_local;
use raincheck_core::{layout, KeyAction, Keycode, PendingChange};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Group {
    All,
    Connection,
    Lighting,
    Power,
    Yours,
}

struct Shortcut {
    combo: String,
    does: String,
}

type FactoryGroup = (Group, &'static str, Vec<(&'static str, &'static str)>);

/// The Wobkey factory shortcuts (from the manual and the probe).
fn factory() -> Vec<FactoryGroup> {
    vec![
        (
            Group::Connection,
            "Connection",
            vec![
                ("Fn + Tab", "Wired / 2.4 GHz / Bluetooth"),
                ("Fn + F1 / F2 / F3", "Bluetooth 1, 2, 3"),
                ("Fn + F1–F3, hold", "Pair that slot"),
                ("Fn + H", "Ultra-low latency"),
                ("Fn + M, hold 3 s", "Mac / Windows layout"),
            ],
        ),
        (
            Group::Lighting,
            "Lighting",
            vec![
                ("Fn + Backspace", "On / off"),
                ("Fn + \\", "Next effect"),
                ("Fn + Enter", "Next color"),
                ("Fn + ↑ / ↓", "Brighter / dimmer"),
                ("Fn + ← / →", "Slower / faster"),
                ("Fn + [ / ]", "Less / more saturation"),
            ],
        ),
        (
            Group::Power,
            "Power and safety",
            vec![
                ("Fn + Space, hold", "Show battery level"),
                ("Fn + Win", "Lock Windows key"),
                ("Esc, hold 3 s", "Factory reset"),
            ],
        ),
    ]
}

/// What a Fn-layer keycode does, if it's worth listing.
fn describe(code: Keycode) -> Option<(String, String)> {
    if let Some(l) = rgb_label(code) {
        return Some((l.to_string(), format!("Lighting: {}", l.to_lowercase())));
    }
    match code.decode() {
        KeyAction::Transparent | KeyAction::NoOp | KeyAction::Firmware => None,
        _ => Some((code.short_label(), code.long_label())),
    }
}

/// Fn-layer keys the person set up (or will, once written): queued Fn
/// changes, plus Fn keys that do something where Wobkey printed nothing.
fn custom_fn_keys(app: &AppState) -> Vec<(&'static str, String, String)> {
    let queued: Vec<String> = app.queue.with(|q| {
        q.changes
            .iter()
            .filter_map(|c| match &c.change {
                PendingChange::SetKey {
                    layer: 1, key_id, ..
                } => Some(key_id.clone()),
                _ => None,
            })
            .collect()
    });
    layout::KEYS
        .iter()
        .filter_map(|k| {
            let code = working_code(app, 1, k.id)?;
            let queued = queued.iter().any(|q| q == k.id);
            let mine = queued || k.fn_label.is_none();
            // The real Fn layer repeats most base keys (Fn + Q is Q):
            // that's not a Fn shortcut, so don't list it.
            let same_as_base = working_code(app, 0, k.id) == Some(code);
            if !mine || (same_as_base && !queued) {
                return None;
            }
            describe(code).map(|(short, long)| (k.id, short, long))
        })
        .collect()
}

#[component]
pub fn FnSheetScreen() -> impl IntoView {
    let app = use_app();
    let filter = RwSignal::new(Group::All);
    let query = RwSignal::new(String::new());

    let custom = Memo::new(move |_| custom_fn_keys(&app));
    let fn_labels = Signal::derive(move || {
        custom
            .get()
            .into_iter()
            .map(|(id, short, _)| (id, short))
            .collect::<Vec<_>>()
    });

    let groups = move || {
        let q = query.get().to_lowercase();
        let f = filter.get();
        let mut gs: Vec<(Group, String, Vec<Shortcut>)> = Vec::new();
        let yours: Vec<Shortcut> = custom
            .get()
            .into_iter()
            .map(|(id, _, long)| Shortcut {
                combo: super::key_place(1, id),
                does: long,
            })
            .collect();
        if !yours.is_empty() {
            gs.push((Group::Yours, "Your Fn keys".into(), yours));
        }
        for (g, title, items) in factory() {
            gs.push((
                g,
                title.into(),
                items
                    .into_iter()
                    .map(|(c, d)| Shortcut {
                        combo: c.into(),
                        does: d.into(),
                    })
                    .collect(),
            ));
        }
        gs.into_iter()
            .filter(|(g, _, _)| f == Group::All || *g == f)
            .map(|(g, t, items)| {
                let items: Vec<Shortcut> = items
                    .into_iter()
                    .filter(|s| {
                        q.is_empty()
                            || s.combo.to_lowercase().contains(&q)
                            || s.does.to_lowercase().contains(&q)
                    })
                    .collect();
                (g, t, items)
            })
            .filter(|(_, _, items)| !items.is_empty())
            .collect::<Vec<_>>()
    };

    let print = Callback::new(|_| {
        if let Some(w) = web_sys::window() {
            let _ = w.print();
        }
    });
    let pin = Callback::new(move |_| {
        spawn_local(async move {
            match app.backend().overlay_toggle().await {
                Ok(()) => {
                    if let Some(s) = app.settings.get_untracked().overlay_shortcut {
                        app.toast(format!("Overlay on. {s} shows or hides it anywhere."));
                    }
                }
                Err(e) => app.error(&e),
            }
        });
    });

    let chips = [
        (Group::All, "All"),
        (Group::Connection, "Connection"),
        (Group::Lighting, "Lighting"),
        (Group::Power, "Power"),
    ];

    view! {
        <main class="glass-1 panel-main fnsheet">
            <div class="screen-head">
                <div>
                    <h1 class="t-display">"Fn cheat sheet"</h1>
                    <p class="t-body">"Hold "<strong>"Fn"</strong>" and press a key. Blue labels show what happens."</p>
                </div>
                <div class="row no-print">
                    <Button variant=Variant::Secondary on_click=print>"Print"</Button>
                    <Button on_click=pin>"Pin as overlay"</Button>
                </div>
            </div>
            <div class="grow fnsheet__kb">
                <Keyboard mode=KbMode::Both u=40.0 fn_labels=fn_labels/>
            </div>
            <div class="fnsheet__legend">
                <span class="fnsheet__key"><span class="fnsheet__swatch"></span>"Fn action"</span>
                <span class="fnsheet__key"><span class="fnsheet__swatch fnsheet__swatch--unknown"></span>"“?” is a Wobkey function, not identified yet"</span>
                <span>"Pin as overlay keeps a small copy on top of other windows. Your overlay shortcut shows or hides it."</span>
            </div>
        </main>
        <aside class="glass-2 panel-side fnsheet__side no-print" aria-label="All shortcuts">
            <SearchBox placeholder="Find a shortcut" value=query/>
            <div class="fnsheet__filters">
                {chips.into_iter().map(|(g, label)| view! {
                    <Filter label=label.to_string() pressed=Signal::derive(move || filter.get() == g)
                        on_click=Callback::new(move |_| filter.set(g))/>
                }).collect_view()}
            </div>
            <div class="fnsheet__groups">
                {move || {
                    let gs = groups();
                    if gs.is_empty() {
                        return view! { <p class="t-small">"No shortcut matches that."</p> }.into_any();
                    }
                    gs.into_iter().map(|(_, title, items)| view! {
                        <div class="fnsheet__group">
                            <div class="t-label">{title}</div>
                            {items.into_iter().map(|s| view! {
                                <div class="fnsheet__item">
                                    <KeyChip text=s.combo/>
                                    <span class="t-small fnsheet__does">{s.does}</span>
                                </div>
                            }).collect_view()}
                        </div>
                    }).collect_view().into_any()
                }}
            </div>
        </aside>
    }
}

/// The always-on-top overlay window (`index.html?overlay`): just the
/// keyboard with Fn labels, on a transparent background.
#[component]
pub fn FnOverlay() -> impl IntoView {
    let app = use_app();
    let custom = Memo::new(move |_| custom_fn_keys(&app));
    let fn_labels = Signal::derive(move || {
        custom
            .get()
            .into_iter()
            .map(|(id, short, _)| (id, short))
            .collect::<Vec<_>>()
    });
    view! {
        <div class="fn-overlay" data-tauri-drag-region="">
            <Keyboard mode=KbMode::Both u=40.0 fn_labels=fn_labels/>
        </div>
    }
}
