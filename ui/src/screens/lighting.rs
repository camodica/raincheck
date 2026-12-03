//! Lighting screen: read-only status and the experimental lighting-keys
//! rebind. Workstream D owns this file. Design: `Lighting.dc.html`.

use super::working_code;
use crate::components::icons::{Icon, Svg};
use crate::components::keyboard::{KbMode, Keyboard};
use crate::components::primitives::{Alert, AlertTone, KeyChip};
use crate::state::{use_app, Screen};
use leptos::prelude::*;
use leptos::task::spawn_local;
use raincheck_core::{Keycode, LightingState};

/// The eight actions, in the order they go on the keys.
const ACTIONS: [(&str, u16); 8] = [
    ("On / off", 0x7820),
    ("Effect", 0x7821),
    ("Dimmer", 0x7828),
    ("Brighter", 0x7827),
    ("Slower", 0x782A),
    ("Faster", 0x7829),
    ("Hue", 0x7823),
    ("Sat", 0x7825),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    FRow,
    Numbers,
    Wobkey,
}

impl Place {
    const ALL: [Place; 3] = [Place::FRow, Place::Numbers, Place::Wobkey];

    fn label(self) -> &'static str {
        match self {
            Place::FRow => "F5 – F12 · suggested",
            Place::Numbers => "Number row",
            Place::Wobkey => "Wobkey spots",
        }
    }

    /// Keys shown, with "_" for the gap between F8 and F9.
    fn shown(self) -> Vec<&'static str> {
        match self {
            Place::FRow => vec!["F5", "F6", "F7", "F8", "_", "F9", "F10", "F11", "F12"],
            Place::Numbers => vec!["D1", "D2", "D3", "D4", "D5", "D6", "D7", "D8"],
            Place::Wobkey => vec!["Bksp", "Enter", "Down", "Up", "Left", "Right", "LBr", "RBr"],
        }
    }

    fn keys(self) -> Vec<&'static str> {
        self.shown().into_iter().filter(|k| *k != "_").collect()
    }
}

fn effect_text(l: &LightingState) -> (String, String) {
    (l.effect.to_string(), "of 19 · name unknown".into())
}

fn pct(v: u8) -> u32 {
    (v as u32 * 100 + 127) / 255
}

fn speed_text(s: u8) -> String {
    match s {
        0 => "Slowest".into(),
        1 => "Slow".into(),
        2 => "Medium".into(),
        3 => "Fast".into(),
        4 => "Fastest".into(),
        v => format!("{}%", pct(v)),
    }
}

fn speed_frac(s: u8) -> u32 {
    if s <= 4 {
        s as u32 * 25
    } else {
        pct(s)
    }
}

#[component]
fn Stat(
    #[prop(into)] label: String,
    #[prop(into)] value: String,
    #[prop(optional)] meter: Option<u32>,
    #[prop(optional, into)] note: Option<String>,
    #[prop(optional, into)] swatch: Option<String>,
) -> impl IntoView {
    view! {
        <div class="lighting__stat">
            <span class="t-label">{label}</span>
            <div class="row">
                {swatch.map(|c| view! { <span class="lighting__swatch" style=format!("background:{c}")></span> })}
                <span class="t-title">{value}</span>
            </div>
            {meter.map(|m| view! { <div class="meter"><div class="meter__fill" style=format!("width:{}%", m.clamp(2, 100))></div></div> })}
            {note.map(|n| view! { <span class="t-caption lighting__note">{n}</span> })}
        </div>
    }
}

#[component]
pub fn LightingScreen() -> impl IntoView {
    let app = use_app();
    let state = RwSignal::new(
        app.snapshot
            .with_untracked(|s| s.as_ref().and_then(|s| s.lighting.clone())),
    );
    let reading = RwSignal::new(false);
    let read = move || {
        reading.set(true);
        spawn_local(async move {
            match app.backend().lighting().await {
                Ok(l) => state.set(Some(l)),
                Err(e) => app.error(&e),
            }
            reading.set(false);
        });
    };
    if app.status.get_untracked().is_connected() {
        read();
    }

    let place = RwSignal::new(Place::FRow);
    let profile = RwSignal::new(None::<String>);
    spawn_local(async move {
        if let Ok(list) = app.backend().profiles_list().await {
            profile.set(list.into_iter().find(|p| p.live).map(|p| p.name));
        }
    });

    // Keys where the action isn't already in place (queued or on the board).
    let todo = move || {
        let p = place.get();
        if p == Place::Wobkey {
            return vec![];
        }
        p.keys()
            .into_iter()
            .zip(ACTIONS)
            .filter(|(id, (_, code))| working_code(&app, 1, id) != Some(Keycode(*code)))
            .map(|(id, (_, code))| (id, Keycode(code)))
            .collect::<Vec<_>>()
    };

    let add = move |_| {
        let changes = todo();
        let n = changes.len();
        spawn_local(async move {
            let b = app.backend();
            for (id, code) in changes {
                match b.queue_set_key(1, id, code).await {
                    Ok(q) => app.queue.set(q),
                    Err(e) => return app.error(&e),
                }
            }
            app.toast(format!(
                "{n} lighting keys added. Write them from the Keymap screen."
            ));
        });
    };

    let note = move || {
        let p = place.get();
        let (text, warn) = match p {
            Place::FRow => ("Fn + F5 to F12 hold Wobkey functions Raincheck can't read (likely media keys). Adding the row replaces them. If you used them, pick another row.".to_string(), true),
            Place::Numbers => {
                let taken: Vec<String> = p
                    .keys()
                    .into_iter()
                    .filter(|id| {
                        working_code(&app, 1, id).is_some_and(|c| {
                            !matches!(c.decode(), raincheck_core::KeyAction::Transparent | raincheck_core::KeyAction::NoOp)
                        })
                    })
                    .map(|id| super::key_place(1, id))
                    .collect();
                if taken.is_empty() {
                    ("Fn + 1 to 8 do nothing on your keyboard today, so nothing is lost.".to_string(), false)
                } else {
                    (format!("{} already do something. These would replace them.", taken.join(", ")), true)
                }
            }
            Place::Wobkey => ("Already set up on your keyboard. Nothing to add: this just shows where they live.".to_string(), false),
        };
        view! { <div class=if warn { "lighting__callout lighting__callout--warn" } else { "lighting__callout" }>{text}</div> }
    };

    let stats = move || match state.get() {
        Some(l) => {
            let (eff, eff_note) = effect_text(&l);
            let hue = (l.hue as u32 * 360 + 127) / 255;
            let sat = pct(l.saturation);
            let b = pct(l.brightness);
            view! {
                <Stat label="Effect" value=eff note=eff_note/>
                <Stat label="Brightness" value=format!("{b}%") meter=b
                    note=if b < 5 { "Lights off or lowest" } else { "Fn + ↑ / ↓ to change" }/>
                <Stat label="Speed" value=speed_text(l.speed) meter=speed_frac(l.speed)/>
                <Stat label="Color" value=format!("{hue}°") swatch=format!("hsl({hue} {sat}% 50%)")
                    note=format!("Hue · saturation {sat}%")/>
            }
            .into_any()
        }
        None => view! {
            <Stat label="Effect" value="—" note="Not read yet"/>
            <Stat label="Brightness" value="—"/>
            <Stat label="Speed" value="—"/>
            <Stat label="Color" value="—"/>
        }
        .into_any(),
    };

    view! {
        <main class="glass-1 panel-main lighting">
            <div class="screen-head">
                <div>
                    <div class="row">
                        <h1 class="t-display">"Lighting"</h1>
                        <span class="lighting__tag">"Read only"</span>
                    </div>
                    <p class="t-body">"What your keyboard is set to right now. The app can read it but not set it."</p>
                </div>
                <button type="button" class="btn btn--secondary lighting__reread"
                    disabled=move || reading.get() || !app.status.get().is_connected()
                    on:click=move |_| read()>
                    <svg aria-hidden="true" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5"/></svg>
                    "Read again"
                </button>
            </div>
            <div class="lighting__stats">{stats}</div>
            <section class="lighting__card" aria-labelledby="lk-title">
                <div class="lighting__card-head">
                    <div>
                        <div class="row">
                            <h2 id="lk-title" class="t-heading">"Lighting keys"</h2>
                            <span class="badge badge--caution">"Experimental"</span>
                        </div>
                        <p class="t-small">"Put every lighting control in one easy row, so you don't have to remember Wobkey's spots."</p>
                    </div>
                    <div class="seg" role="radiogroup" aria-label="Where to put them">
                        {Place::ALL.into_iter().map(|p| view! {
                            <button type="button" role="radio" class="seg__item"
                                aria-checked=move || (place.get() == p).to_string()
                                aria-selected=move || (place.get() == p).to_string()
                                on:click=move |_| place.set(p)>{p.label()}</button>
                        }).collect_view()}
                    </div>
                </div>
                {move || {
                    let p = place.get();
                    let ids = p.keys();
                    let labels: Vec<(&'static str, String)> = ids.iter().zip(ACTIONS).map(|(id, (l, _))| (*id, l.to_string())).collect();
                    let changed: Vec<String> = if p == Place::Wobkey { vec![] } else { ids.iter().map(|s| s.to_string()).collect() };
                    view! {
                        <div class="lighting__keys">
                            <Keyboard only=vec!["Fn"] mode=KbMode::Fn bare=true u=52.0/>
                            <span class="lighting__plus">"+"</span>
                            <Keyboard only=p.shown() mode=KbMode::Both bare=true u=52.0 fn_labels=labels changed=changed/>
                        </div>
                    }
                }}
                {note}
                <div class="grow"></div>
                <div class="lighting__foot">
                    <span class="t-caption lighting__fine">
                        {move || {
                            let n = todo().len();
                            let prof = profile.get().unwrap_or_else(|| "current".into());
                            if place.get() == Place::Wobkey {
                                "These keep working whatever you pick.".to_string()
                            } else if n == 0 {
                                "These are already on your keyboard or waiting to be written.".to_string()
                            } else {
                                format!("Adds {n} key changes to the {prof} profile. Nothing reaches the keyboard until you press Write, and Undo takes it back. Test one key after writing.")
                            }
                        }}
                    </span>
                    <button type="button" class="btn btn--primary" disabled=move || todo().is_empty() on:click=add>
                        <Svg icon=Icon::Sun size=16/>
                        {move || if place.get() == Place::Wobkey { "Nothing to add" } else if todo().is_empty() { "Added" } else { "Add lighting keys" }}
                    </button>
                </div>
            </section>
        </main>
        <aside class="glass-2 panel-side lighting__side">
            <div class="t-label">"Why can't the app set it?"</div>
            <p class="t-small">"Your keyboard reports its lighting but ignores changes sent from apps. Only key presses on the keyboard itself can change it, so the app puts the controls on keys you'll remember."</p>
            <div class="t-label lighting__spots">"Wobkey's spots today"</div>
            <div class="lighting__combos">
                {[("Bksp", "On / off"), ("\\", "Next effect"), ("Enter", "Next color"), ("↑ ↓", "Brighter / dimmer"), ("← →", "Slower / faster"), ("[ ]", "Less / more saturation")]
                    .into_iter().map(|(k, d)| view! {
                        <div class="lighting__combo"><KeyChip text=format!("Fn + {k}")/><span class="t-caption">{d}</span></div>
                    }).collect_view()}
            </div>
            <p class="t-caption lighting__fine">"These keep working alongside the new row."</p>
            {move || (!app.status.get().is_connected()).then(|| view! {
                <Alert tone=AlertTone::Info><span>"Plug in your keyboard to read its lighting."</span></Alert>
            })}
            <div class="grow"></div>
            <a href="#" class="connect__link" on:click=move |ev| { ev.prevent_default(); app.screen.set(Screen::FnSheet); }>"See every Fn shortcut"</a>
        </aside>
    }
}
