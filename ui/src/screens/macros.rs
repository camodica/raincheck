//! Macros screen: slot list, step editor, record, memory meter. Workstream D
//! owns this file. Design: `Macros.dc.html`.
//!
//! Edits live in a local draft and are queued as one `SetMacros` change
//! (any earlier `SetMacros` in the queue is replaced), so the queue always
//! holds at most one macro change and Undo takes all macro edits back.

use super::{hid_from_code, hid_name, key_place, keys_with_code, plural, working_macros};
use crate::components::icons::{Icon, Svg};
use crate::components::primitives::{Alert, AlertTone, Button, KeyChip, Variant};
use crate::state::{use_app, AppState, Modal, Screen};
use leptos::prelude::*;
use leptos::task::spawn_local;
use raincheck_core::{macros, Keycode, Macro, MacroStep, PendingChange};

/// Usable macro bytes (the last byte is the write guard).
const CAP: usize = macros::CAPACITY;

/// One row in the step list. A row can stand for several steps
/// ("Release all keys" = the trailing key-ups).
#[derive(Clone, Debug, PartialEq)]
struct Row {
    verb: &'static str,
    what: String,
    /// Monospace chip (a key) vs plain text.
    mono: bool,
    /// Indices into `Macro::steps`, contiguous and ascending.
    idx: Vec<usize>,
}

fn rows(steps: &[MacroStep]) -> Vec<Row> {
    // Find a trailing run of key-ups that releases everything still held.
    let mut tail_start = steps.len();
    while tail_start > 0 && matches!(steps[tail_start - 1], MacroStep::Up(_)) {
        tail_start -= 1;
    }
    let mut held: Vec<u8> = Vec::new();
    for s in &steps[..tail_start] {
        match s {
            MacroStep::Down(k) => held.push(*k),
            MacroStep::Up(k) => held.retain(|h| h != k),
            _ => {}
        }
    }
    let mut ups: Vec<u8> = steps[tail_start..]
        .iter()
        .filter_map(|s| match s {
            MacroStep::Up(k) => Some(*k),
            _ => None,
        })
        .collect();
    held.sort_unstable();
    ups.sort_unstable();
    let collapse = steps.len() - tail_start >= 2 && held == ups;

    let end = if collapse { tail_start } else { steps.len() };
    let mut out: Vec<Row> = steps[..end]
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let (verb, what, mono) = match s {
                MacroStep::Tap(k) => ("Press", hid_name(*k), true),
                MacroStep::Down(k) => ("Hold", hid_name(*k), true),
                MacroStep::Up(k) => ("Release", hid_name(*k), true),
                MacroStep::Text(t) => ("Type", format!("“{t}”"), false),
                MacroStep::Delay(ms) => ("Wait", format!("{ms} ms"), false),
            };
            Row {
                verb,
                what,
                mono,
                idx: vec![i],
            }
        })
        .collect();
    if collapse {
        out.push(Row {
            verb: "Release",
            what: "All keys".into(),
            mono: false,
            idx: (tail_start..steps.len()).collect(),
        });
    }
    out
}

/// Move the steps of one row into another row's place (dragging up puts
/// it before the target, dragging down puts it after).
fn move_row(steps: &mut Vec<MacroStep>, from: &[usize], to: &[usize]) {
    let (Some(&a), Some(&b), Some(&ta), Some(&tb)) =
        (from.first(), from.last(), to.first(), to.last())
    else {
        return;
    };
    if (a..=b).contains(&ta) || tb >= steps.len() {
        return;
    }
    let block: Vec<MacroStep> = steps.drain(a..=b).collect();
    let at = if ta > b { tb + 1 - block.len() } else { ta };
    for (i, s) in block.into_iter().enumerate() {
        steps.insert(at + i, s);
    }
}

/// Turn adjacent Down(k), Up(k) pairs into Tap(k) (after recording).
fn tidy(steps: Vec<MacroStep>) -> Vec<MacroStep> {
    let mut out: Vec<MacroStep> = Vec::with_capacity(steps.len());
    for s in steps {
        if let (MacroStep::Up(k), Some(MacroStep::Down(d))) = (&s, out.last()) {
            if k == d {
                let k = *k;
                out.pop();
                out.push(MacroStep::Tap(k));
                continue;
            }
        }
        out.push(s);
    }
    out
}

fn is_used(m: &Macro) -> bool {
    !m.steps.is_empty() || !m.name.is_empty()
}

fn display_name(m: &Macro, i: usize) -> String {
    if m.name.trim().is_empty() {
        format!("Macro {}", i + 1)
    } else {
        m.name.clone()
    }
}

/// Where macro `n` is assigned, e.g. "Fn + 1".
fn assigned(app: &AppState, n: usize) -> Option<String> {
    keys_with_code(app, Keycode::macro_key(n as u8))
        .first()
        .map(|(l, id)| key_place(*l, id))
}

/// Queue `draft` as the single pending macro change.
fn commit(app: AppState, draft: Vec<Macro>) {
    spawn_local(async move {
        let b = app.backend();
        let old: Vec<u64> = app.queue.with_untracked(|q| {
            q.changes
                .iter()
                .filter(|c| matches!(c.change, PendingChange::SetMacros { .. }))
                .map(|c| c.id)
                .collect()
        });
        let mut last = None;
        for id in old {
            match b.queue_undo(id).await {
                Ok(q) => last = Some(q),
                Err(e) => return app.error(&e),
            }
        }
        let mut base = app
            .snapshot
            .with_untracked(|s| s.as_ref().map(|s| s.macros.clone()).unwrap_or_default());
        base.resize(raincheck_core::MACRO_COUNT, Macro::default());
        if draft != base {
            match b.queue_set_macros(draft).await {
                Ok(q) => last = Some(q),
                Err(e) => return app.error(&e),
            }
        }
        if let Some(q) = last {
            app.queue.set(q);
        }
    });
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Capture {
    Tap,
    Hold,
    Record,
}

#[component]
pub fn MacrosScreen() -> impl IntoView {
    let app = use_app();
    let working = Memo::new(move |_| working_macros(&app));
    let draft = RwSignal::new(working.get_untracked());
    Effect::new(move |_| draft.set(working.get()));

    let first_used = working
        .get_untracked()
        .iter()
        .position(is_used)
        .unwrap_or(0);
    let sel = RwSignal::new(first_used);
    let capture = RwSignal::new(None::<Capture>);
    let text_input = RwSignal::new(None::<String>);
    let wait_input = RwSignal::new(None::<String>);
    let dragging = RwSignal::new(None::<Vec<usize>>);

    let edit = move |f: &dyn Fn(&mut Macro)| {
        let mut d = draft.get_untracked();
        f(&mut d[sel.get_untracked()]);
        draft.set(d.clone());
        commit(app, d);
    };
    let push_step = move |s: MacroStep| edit(&|m: &mut Macro| m.steps.push(s.clone()));

    // Keyboard capture for "Press a key", "Hold / release" and Record.
    let down = window_event_listener(leptos::ev::keydown, move |ev| {
        let Some(mode) = capture.get_untracked() else {
            return;
        };
        let Some(k) = hid_from_code(&ev.code()) else {
            return;
        };
        ev.prevent_default();
        if ev.repeat() {
            return;
        }
        match mode {
            Capture::Tap => {
                capture.set(None);
                push_step(MacroStep::Tap(k));
            }
            Capture::Hold => {
                capture.set(None);
                let steps = &draft.get_untracked()[sel.get_untracked()].steps;
                let downs = steps.iter().filter(|s| **s == MacroStep::Down(k)).count();
                let ups = steps.iter().filter(|s| **s == MacroStep::Up(k)).count();
                push_step(if downs > ups {
                    MacroStep::Up(k)
                } else {
                    MacroStep::Down(k)
                });
            }
            Capture::Record => {
                draft.update(|d| d[sel.get_untracked()].steps.push(MacroStep::Down(k)));
            }
        }
    });
    let up = window_event_listener(leptos::ev::keyup, move |ev| {
        if capture.get_untracked() != Some(Capture::Record) {
            return;
        }
        if let Some(k) = hid_from_code(&ev.code()) {
            ev.prevent_default();
            draft.update(|d| d[sel.get_untracked()].steps.push(MacroStep::Up(k)));
        }
    });
    on_cleanup(move || {
        down.remove();
        up.remove();
    });

    let toggle_capture = move |m: Capture| {
        if capture.get_untracked() == Some(m) {
            capture.set(None);
            if m == Capture::Record {
                let mut d = draft.get_untracked();
                let i = sel.get_untracked();
                d[i].steps = tidy(std::mem::take(&mut d[i].steps));
                draft.set(d.clone());
                commit(app, d);
            }
        } else {
            text_input.set(None);
            wait_input.set(None);
            capture.set(Some(m));
        }
    };

    let cur = move || draft.with(|d| d[sel.get()].clone());
    let bytes = Memo::new(move |_| draft.with(|d| macros::encoded_len(d)));
    let used_count = move || draft.with(|d| d.iter().filter(|m| is_used(m)).count());
    let can_write = move || {
        app.status.get().can_write()
            && !app.settings.get().safe_mode
            && !app.queue.get().changes.is_empty()
            && bytes.get() <= CAP
    };

    let new_macro = move |_: leptos::ev::MouseEvent| {
        let d = draft.get_untracked();
        if let Some(i) = d.iter().position(|m| !is_used(m)) {
            sel.set(i);
            edit(&|m: &mut Macro| m.name = "New macro".into());
        }
    };

    let slot_list = move || {
        let s = sel.get();
        draft
            .get()
            .into_iter()
            .enumerate()
            .filter(|(i, m)| is_used(m) || *i == s)
            .map(|(i, m)| {
                let steps = rows(&m.steps).len();
                let place = assigned(&app, i).unwrap_or_else(|| "not on a key".into());
                let meta = format!("{} · {place}", plural(steps, "step", "steps"));
                let name = display_name(&m, i);
                view! {
                    <button type="button" class="macros__slot" aria-pressed=(i == s).to_string()
                        on:click=move |_| { capture.set(None); sel.set(i); }>
                        <span class="macros__bolt"><Svg icon=Icon::Bolt/></span>
                        <span class="macros__slot-text">
                            <span class="macros__slot-name">{name}</span>
                            <span class="macros__slot-meta">{meta}</span>
                        </span>
                    </button>
                }
            })
            .collect_view()
    };

    let step_list = move || {
        let steps = cur().steps;
        let rs = rows(&steps);
        if rs.is_empty() {
            return view! {
                <p class="t-small macros__empty">"No steps yet. Add one below, or press Record and type the keys."</p>
            }
            .into_any();
        }
        view! {
            <ol class="macros__steps">
                {rs.into_iter().enumerate().map(|(n, r)| {
                    let idx = r.idx.clone();
                    let idx_drop = r.idx.clone();
                    let idx_rm = r.idx.clone();
                    view! {
                        <li class="macros__step" draggable="true"
                            on:dragstart=move |_| dragging.set(Some(idx.clone()))
                            on:dragover=|ev| ev.prevent_default()
                            on:drop=move |ev| {
                                ev.prevent_default();
                                if let Some(from) = dragging.get_untracked() {
                                    dragging.set(None);
                                    let to = idx_drop.clone();
                                    edit(&move |m: &mut Macro| move_row(&mut m.steps, &from, &to));
                                }
                            }>
                            <span class="macros__grip" aria-hidden="true"><Svg icon=Icon::Drag size=16/></span>
                            <span class="macros__n">{n + 1}</span>
                            <span class="macros__verb">{r.verb}</span>
                            {if r.mono { view! { <KeyChip text=r.what/> }.into_any() } else { view! { <span class="t-small">{r.what}</span> }.into_any() }}
                            <span class="grow"></span>
                            <button type="button" class="icon-btn icon-btn--sm" aria-label="Remove step" title="Remove step"
                                on:click=move |_| {
                                    let rm = idx_rm.clone();
                                    edit(&move |m: &mut Macro| {
                                        for i in rm.iter().rev() {
                                            if *i < m.steps.len() {
                                                m.steps.remove(*i);
                                            }
                                        }
                                    });
                                }>
                                <Svg icon=Icon::Close/>
                            </button>
                        </li>
                    }
                }).collect_view()}
            </ol>
        }
        .into_any()
    };

    let add_btn = move |label: &'static str, mode: Capture| {
        view! {
            <button type="button" class="macros__add" aria-pressed=move || (capture.get() == Some(mode)).to_string()
                on:click=move |_| toggle_capture(mode)>
                {move || if capture.get() == Some(mode) { "Press any key…" } else { label }}
            </button>
        }
    };

    let text_row = move || {
        text_input.get().map(|t| {
            let bad = !t.chars().all(|c| (' '..='~').contains(&c));
            let empty = t.is_empty();
            view! {
                <div class="macros__inline">
                    <input class="input grow" type="text" placeholder="Text to type" aria-label="Text to type"
                        prop:value=t.clone()
                        on:input=move |ev| text_input.set(Some(event_target_value(&ev)))/>
                    <Button size=crate::components::primitives::Size::Small disabled=Signal::derive(move || bad || empty)
                        on_click=Callback::new(move |_| {
                            if let Some(t) = text_input.get_untracked() {
                                text_input.set(None);
                                push_step(MacroStep::Text(t));
                            }
                        })>"Add text"</Button>
                    <Button size=crate::components::primitives::Size::Small variant=Variant::Quiet
                        on_click=Callback::new(move |_| text_input.set(None))>"Cancel"</Button>
                </div>
                {bad.then(|| view! { <p class="t-small macros__err">"Only plain letters, numbers and symbols you can see on the keyboard. No accents or emoji."</p> })}
            }
        })
    };

    let wait_row = move || {
        wait_input.get().map(|t| {
            let ms = t.trim().parse::<u32>().ok().filter(|v| *v > 0 && *v <= 60_000);
            view! {
                <div class="macros__inline">
                    <input class="input macros__ms" type="number" min="1" max="60000" aria-label="Milliseconds"
                        prop:value=t.clone()
                        on:input=move |ev| wait_input.set(Some(event_target_value(&ev)))/>
                    <span class="t-small">"milliseconds"</span>
                    <span class="grow"></span>
                    <Button size=crate::components::primitives::Size::Small disabled=Signal::derive(move || ms.is_none())
                        on_click=Callback::new(move |_| {
                            if let Some(v) = ms {
                                wait_input.set(None);
                                push_step(MacroStep::Delay(v));
                            }
                        })>"Add wait"</Button>
                    <Button size=crate::components::primitives::Size::Small variant=Variant::Quiet
                        on_click=Callback::new(move |_| wait_input.set(None))>"Cancel"</Button>
                </div>
            }
        })
    };

    let runs_on = move || {
        let i = sel.get();
        // Track the queue and snapshot so this updates after remaps.
        app.queue.track();
        app.snapshot.track();
        assigned(&app, i).unwrap_or_else(|| "Not on a key yet".into())
    };

    let offline = move || app.snapshot.with(|s| s.is_none());

    view! {
        <aside class="glass-2 panel-side macros__side" aria-label="Macro slots">
            <div class="macros__side-head">
                <span class="t-label">"Macro slots"</span>
                <span class="t-caption macros__count">{move || format!("{} of 16 used", used_count())}</span>
            </div>
            <div class="macros__slots">{slot_list}</div>
            <button type="button" class="macros__new" disabled=move || { used_count() >= 16 } on:click=new_macro>
                <Svg icon=Icon::Plus size=16/>"New macro"
            </button>
            <div class="grow"></div>
            <div class="macros__mem">
                <div class="macros__mem-head">
                    <span>"Macro memory"</span>
                    <span class="macros__mem-n">{move || format!("{} of {CAP} bytes", bytes.get())}</span>
                </div>
                <div class=move || { if bytes.get() > CAP { "meter meter--over" } else { "meter" } }>
                    <div class="meter__fill" style=move || format!("width:{}%", (bytes.get() * 100 / CAP).clamp(if bytes.get() > 0 { 1 } else { 0 }, 100))></div>
                </div>
            </div>
        </aside>
        <main class="glass-1 panel-main macros__main">
            <div>
                <h1 class="t-display">"Macros"</h1>
                <p class="t-body">"One key press that types a whole sequence for you."</p>
            </div>
            {move || offline().then(|| view! {
                <Alert tone=AlertTone::Info><span>"Plug in your keyboard to see the macros on it."</span></Alert>
            })}
            <div class="macros__fields">
                <label class="field grow">"Name"
                    <input class="input macros__name" type="text" maxlength="40"
                        prop:value=move || cur().name
                        on:input=move |ev| { let v = event_target_value(&ev); draft.update(|d| d[sel.get_untracked()].name = v); }
                        on:change=move |_| commit(app, draft.get_untracked())/>
                </label>
                <div class="field">"Runs when you press"
                    <button type="button" class="macros__key"
                        on:click=move |_| {
                            app.layer.set(1);
                            app.screen.set(Screen::Keymap);
                            app.toast(format!("Pick a key, press Change this key, then choose Macros → M{}.", sel.get_untracked()));
                        }>
                        {runs_on}" "<span class="macros__change">"Change"</span>
                    </button>
                </div>
            </div>
            <div class="t-label">"Steps"</div>
            <div class="macros__list">{step_list}</div>
            <div class="macros__adds">
                <span class="macros__add-label">"Add"</span>
                {add_btn("Press a key", Capture::Tap)}
                {add_btn("Hold / release", Capture::Hold)}
                <button type="button" class="macros__add" on:click=move |_| { capture.set(None); wait_input.set(None); text_input.set(Some(String::new())); }>"Type text"</button>
                <button type="button" class="macros__add" on:click=move |_| { capture.set(None); text_input.set(None); wait_input.set(Some("100".into())); }>"Wait"</button>
                <button type="button" class="macros__add macros__rec" aria-pressed=move || (capture.get() == Some(Capture::Record)).to_string()
                    on:click=move |_| toggle_capture(Capture::Record)>
                    <Svg icon=Icon::Record size=16/>
                    {move || if capture.get() == Some(Capture::Record) { "Stop recording" } else { "Record" }}
                </button>
            </div>
            {text_row}
            {wait_row}
            {move || (bytes.get() > CAP).then(|| view! {
                <Alert tone=AlertTone::Danger><span>{format!("Your macros need {} bytes but the keyboard only has {CAP}. Shorten one to write them.", bytes.get())}</span></Alert>
            })}
            <div class="grow"></div>
            <div class="macros__foot">
                <span class="t-small">"Saved here first. Write to keyboard to use it."</span>
                <span class="grow"></span>
                <Button variant=Variant::Danger on_click=Callback::new(move |_| {
                    capture.set(None);
                    edit(&|m: &mut Macro| *m = Macro::default());
                })>"Delete"</Button>
                <Button disabled=Signal::derive(move || !can_write())
                    on_click=Callback::new(move |_| app.modal.set(Some(Modal::WriteConfirm)))>"Write to keyboard"</Button>
            </div>
        </main>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_release_all() {
        let s = vec![
            MacroStep::Down(0xE0),
            MacroStep::Down(0xE1),
            MacroStep::Tap(0x29),
            MacroStep::Up(0xE1),
            MacroStep::Up(0xE0),
        ];
        let r = rows(&s);
        assert_eq!(r.len(), 4);
        assert_eq!(r[3].what, "All keys");
        assert_eq!(r[3].idx, vec![3, 4]);
    }

    #[test]
    fn tidy_pairs() {
        let s = vec![
            MacroStep::Down(4),
            MacroStep::Up(4),
            MacroStep::Down(0xE0),
            MacroStep::Down(5),
            MacroStep::Up(5),
            MacroStep::Up(0xE0),
        ];
        assert_eq!(
            tidy(s),
            vec![
                MacroStep::Tap(4),
                MacroStep::Down(0xE0),
                MacroStep::Tap(5),
                MacroStep::Up(0xE0)
            ]
        );
    }

    #[test]
    fn moves_rows() {
        let mut s = vec![MacroStep::Tap(4), MacroStep::Tap(5), MacroStep::Tap(6)];
        move_row(&mut s, &[2], &[0]);
        assert_eq!(
            s,
            vec![MacroStep::Tap(6), MacroStep::Tap(4), MacroStep::Tap(5)]
        );
        move_row(&mut s, &[0], &[2]);
        assert_eq!(
            s,
            vec![MacroStep::Tap(4), MacroStep::Tap(5), MacroStep::Tap(6)]
        );
    }
}
