//! Profiles screen: saved setups with keyboard thumbnails, load, save,
//! import and export. Workstream D owns this file. Design: `Profiles.dc.html`.

use super::plural;
use crate::components::icons::{Icon, Svg};
use crate::components::keyboard::{KbMode, Keyboard};
use crate::components::primitives::{Alert, AlertTone, Button, ModalShell, Variant};
use crate::state::{use_app, AppState, Screen};
use leptos::prelude::*;
use leptos::task::spawn_local;
use raincheck_core::{layout, profile::ProfileMeta, PendingChange};

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// "2026-12-01T18:00:00Z" -> "Dec 1".
fn short_date(rfc3339: &str) -> Option<String> {
    let mut parts = rfc3339.get(..10)?.split('-');
    let _year = parts.next()?;
    let m: usize = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    Some(format!("{} {d}", MONTHS.get(m.checked_sub(1)?)?))
}

fn meta_line(p: &ProfileMeta) -> String {
    if p.builtin {
        return "Factory layout · built in, can't be edited".into();
    }
    let mut parts = vec![plural(p.macro_count, "macro", "macros")];
    if let Some(d) = short_date(&p.saved) {
        parts.push(format!("saved {d}"));
    }
    parts.join(" · ")
}

/// Keys on the base layer that differ from the factory layout, including
/// queued changes (blue dots on the live profile's thumbnail).
fn changed_from_factory(app: &AppState) -> Vec<String> {
    layout::KEYS
        .iter()
        .filter(|k| super::working_code(app, 0, k.id).is_some_and(|c| c != k.default_code))
        .map(|k| k.id.to_string())
        .chain(app.queue.with(|q| {
            q.changes
                .iter()
                .filter_map(|c| match &c.change {
                    PendingChange::SetKey { key_id, .. } => Some(key_id.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        }))
        .collect()
}

fn valid_name(n: &str) -> bool {
    let n = n.trim();
    !n.is_empty()
        && n.len() <= 40
        && !n
            .chars()
            .any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

#[derive(Clone, PartialEq)]
enum Dialog {
    Save,
    Import,
    Export(String),
    Delete(String),
}

#[component]
pub fn ProfilesScreen() -> impl IntoView {
    let app = use_app();
    let list = RwSignal::new(Vec::<ProfileMeta>::new());
    let sel = RwSignal::new(0usize);
    let dialog = RwSignal::new(None::<Dialog>);
    let menu = RwSignal::new(None::<String>);
    let field = RwSignal::new(String::new());
    let busy = RwSignal::new(false);

    let reload = move || {
        spawn_local(async move {
            match app.backend().profiles_list().await {
                Ok(l) => {
                    if let Some(i) = l.iter().position(|p| p.live) {
                        if sel.get_untracked() >= l.len() {
                            sel.set(i);
                        }
                    }
                    list.set(l);
                }
                Err(e) => app.error(&e),
            }
        });
    };
    reload();
    if let Some(i) = list.get_untracked().iter().position(|p| p.live) {
        sel.set(i);
    }

    let open = move |d: Dialog| {
        menu.set(None);
        field.set(match &d {
            Dialog::Save => String::new(),
            Dialog::Import => String::from("Downloads\\"),
            Dialog::Export(n) => format!("Downloads\\{n}.rainy75.json"),
            Dialog::Delete(_) => String::new(),
        });
        dialog.set(Some(d));
    };
    let close = Callback::new(move |_| dialog.set(None));

    let load = move |name: String| {
        spawn_local(async move {
            match app.backend().profile_load(&name).await {
                Ok(q) => {
                    let n = q.changes.len();
                    app.queue.set(q);
                    app.screen.set(Screen::Keymap);
                    app.toast(format!(
                        "{name} loaded: {}. Check them, then Write.",
                        plural(n, "change to write", "changes to write")
                    ));
                }
                Err(e) => app.error(&e),
            }
        });
    };

    let confirm = Callback::new(move |_| {
        let Some(d) = dialog.get_untracked() else {
            return;
        };
        let text = field.get_untracked().trim().to_string();
        busy.set(true);
        spawn_local(async move {
            let b = app.backend();
            let r = match &d {
                Dialog::Save => b
                    .profile_save(&text)
                    .await
                    .map(|p| format!("Saved {} on this PC.", p.name)),
                Dialog::Import => b
                    .profile_import(&text)
                    .await
                    .map(|p| format!("Imported {}.", p.name)),
                Dialog::Export(n) => b
                    .profile_export(n, &text)
                    .await
                    .map(|_| format!("Exported {n} to {text}.")),
                Dialog::Delete(n) => b.profile_delete(n).await.map(|_| format!("Deleted {n}.")),
            };
            busy.set(false);
            match r {
                Ok(msg) => {
                    dialog.set(None);
                    app.toast(msg);
                    reload();
                }
                Err(e) => app.error(&e),
            }
        });
    });

    let cards = move || {
        let s = sel.get();
        list.get()
            .into_iter()
            .enumerate()
            .map(|(i, p)| {
                let on = i == s;
                let changed = if p.live {
                    changed_from_factory(&app)
                } else {
                    vec![]
                };
                let name = p.name.clone();
                let name_cta = p.name.clone();
                let name_exp = p.name.clone();
                let name_menu = p.name.clone();
                let name_menu2 = p.name.clone();
                let name_del = p.name.clone();
                let live = p.live;
                let builtin = p.builtin;
                let meta = meta_line(&p);
                view! {
                    <div class=if on { "profiles__card profiles__card--on" } else { "profiles__card" }>
                        <button type="button" class="profiles__pick" aria-pressed=on.to_string()
                            aria-label=format!("Select profile {name}") on:click=move |_| sel.set(i)>
                            <div class="profiles__thumb">
                                <Keyboard mode=KbMode::Base u=19.0 changed=changed/>
                            </div>
                            <div class="row">
                                <span class="t-heading">{name.clone()}</span>
                                {live.then(|| view! { <span class="badge badge--success">"On keyboard"</span> })}
                            </div>
                            <div class="t-small">{meta}</div>
                        </button>
                        <div class="profiles__actions">
                            {if live {
                                view! {
                                    <button type="button" class="btn btn--secondary btn--sm grow"
                                        on:click=move |_| app.screen.set(Screen::Keymap)>"Edit keys"</button>
                                }.into_any()
                            } else {
                                view! {
                                    <button type="button" class="btn btn--primary btn--sm grow"
                                        on:click=move |_| load(name_cta.clone())>"Load to keyboard"</button>
                                }.into_any()
                            }}
                            <button type="button" class="btn btn--secondary btn--sm"
                                on:click=move |_| open(Dialog::Export(name_exp.clone()))>"Export"</button>
                            <div class="profiles__more">
                                <button type="button" class="icon-btn icon-btn--sm profiles__more-btn" aria-label="More actions" title="More actions"
                                    aria-expanded=move || (menu.get().as_deref() == Some(name_menu.as_str())).to_string()
                                    on:click=move |_| menu.update(|m| *m = if m.as_deref() == Some(name_menu2.as_str()) { None } else { Some(name_menu2.clone()) })>
                                    <Svg icon=Icon::More/>
                                </button>
                                {
                                    let name_del = name_del.clone();
                                    move || (menu.get().as_deref() == Some(name_del.as_str())).then(|| {
                                        let n = name_del.clone();
                                        view! {
                                            <div class="profiles__menu glass-3" role="menu">
                                                {if builtin {
                                                    view! { <span class="t-small profiles__menu-note">"Built-in profiles can't be deleted."</span> }.into_any()
                                                } else {
                                                    view! { <button type="button" role="menuitem" class="profiles__menu-item profiles__menu-item--danger"
                                                        on:click=move |_| open(Dialog::Delete(n.clone()))>"Delete…"</button> }.into_any()
                                                }}
                                            </div>
                                        }
                                    })
                                }
                            </div>
                        </div>
                    </div>
                }
            })
            .collect_view()
    };

    let dialog_view = move || {
        dialog.get().map(|d| {
            let (title, sub, label, cta, danger): (String, String, &str, &str, bool) = match &d {
                Dialog::Save => (
                    "Save current setup".into(),
                    "Saves every key and macro, including changes you haven't written yet.".into(),
                    "Name",
                    "Save",
                    false,
                ),
                Dialog::Import => (
                    "Import a profile".into(),
                    "Choose a .rainy75.json file. Raincheck checks it's for a Rainy75 and has no keys that could reset the keyboard.".into(),
                    "File path",
                    "Import",
                    false,
                ),
                Dialog::Export(n) => (
                    format!("Export {n}"),
                    "Writes a copy you can back up or share.".into(),
                    "Save to",
                    "Export",
                    false,
                ),
                Dialog::Delete(n) => (
                    format!("Delete {n}?"),
                    "The file is removed from this PC. Your keyboard isn't changed.".into(),
                    "",
                    "Delete",
                    true,
                ),
            };
            let is_save = d == Dialog::Save;
            let needs_field = !label.is_empty();
            let invalid = Signal::derive(move || {
                let v = field.get();
                busy.get()
                    || (needs_field && v.trim().is_empty())
                    || (is_save && !valid_name(&v))
            });
            view! {
                <ModalShell title=title subtitle=sub on_close=close>
                    {needs_field.then(|| view! {
                        <label class="field">{label}
                            <input class="input" type="text" spellcheck="false"
                                prop:value=move || field.get()
                                on:input=move |ev| field.set(event_target_value(&ev))
                                on:keydown=move |ev: web_sys::KeyboardEvent| if ev.key() == "Enter" && !invalid.get_untracked() { confirm.run(()) }/>
                        </label>
                    })}
                    {(!is_save && needs_field).then(|| view! {
                        <p class="t-caption profiles__hint">"Paths without a drive letter start in your user folder."</p>
                    })}
                    {(is_save && !field.get_untracked().is_empty() && !valid_name(&field.get_untracked())).then(|| view! {
                        <p class="t-caption profiles__err">"Use a short name without \\ / : * ? \" < > |"</p>
                    })}
                    <div class="modal__foot">
                        <Button variant=Variant::Secondary on_click=close>"Cancel"</Button>
                        {if danger {
                            view! { <button type="button" class="btn profiles__danger" disabled=move || busy.get() on:click=move |_| confirm.run(())>{cta}</button> }.into_any()
                        } else {
                            view! { <Button disabled=invalid on_click=confirm>{cta}</Button> }.into_any()
                        }}
                    </div>
                </ModalShell>
            }
        })
    };

    view! {
        <main class="glass-1 panel-main profiles" on:click=move |ev| {
            // Close the ⋯ menu on any click outside it.
            let inside = ev.target()
                .and_then(|t| wasm_bindgen::JsCast::dyn_into::<web_sys::Element>(t).ok())
                .and_then(|el| el.closest(".profiles__more").ok().flatten())
                .is_some();
            if !inside { menu.set(None); }
        }>
            <div class="screen-head">
                <div>
                    <h1 class="t-display">"Profiles"</h1>
                    <p class="t-body">"Whole setups saved on this PC. Your keyboard holds one at a time; loading one writes it."</p>
                </div>
                <div class="row">
                    <Button variant=Variant::Secondary on_click=Callback::new(move |_| open(Dialog::Import))>"Import file"</Button>
                    <Button disabled=Signal::derive(move || app.snapshot.with(|s| s.is_none()))
                        on_click=Callback::new(move |_| open(Dialog::Save))>"Save current setup"</Button>
                </div>
            </div>
            {move || (!app.status.get().can_write() && app.status.get().is_connected()).then(|| view! {
                <Alert tone=AlertTone::Caution><span>"Connected over 2.4 GHz, so loading a profile queues its changes but can't write them. Plug in the cable to write."</span></Alert>
            })}
            <div class="profiles__grid">{cards}</div>
            {move || list.with(|l| l.is_empty()).then(|| view! {
                <p class="t-small">"No profiles yet. Save your current setup to make one."</p>
            })}
            <div class="grow"></div>
            <p class="t-small">"Profiles are .rainy75.json files in Documents\\Raincheck. Export one to back it up or share it."</p>
        </main>
        {dialog_view}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(short_date("2026-12-01T18:00:00Z").as_deref(), Some("Dec 1"));
        assert_eq!(
            short_date("2026-11-28T20:00:00Z").as_deref(),
            Some("Nov 28")
        );
        assert_eq!(short_date(""), None);
    }

    #[test]
    fn names() {
        assert!(valid_name("Gaming"));
        assert!(!valid_name("  "));
        assert!(!valid_name("a/b"));
    }
}
