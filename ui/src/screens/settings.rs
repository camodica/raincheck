//! Settings: device info, safe mode, backups, overlay shortcut, reduce
//! transparency, diagnostics. Workstream D owns this file. Design:
//! `Settings.dc.html`.

use crate::backend::Backend;
use crate::components::primitives::{Checkbox, KeyChip, Toggle};
use crate::state::{use_app, Modal};
use leptos::prelude::*;
use leptos::task::spawn_local;
use raincheck_core::{fingerprint::Link, ConnectionStatus, Settings};

/// Build "Ctrl+Alt+K" from a key event, or None for a bare modifier.
fn shortcut_from(ev: &web_sys::KeyboardEvent) -> Option<String> {
    let code = ev.code();
    let key = if let Some(c) = code.strip_prefix("Key") {
        c.to_string()
    } else if let Some(d) = code.strip_prefix("Digit") {
        d.to_string()
    } else {
        match code.as_str() {
            "Slash" => "/".into(),
            "Backslash" => "\\".into(),
            "Period" => ".".into(),
            "Comma" => ",".into(),
            "Semicolon" => ";".into(),
            "Quote" => "'".into(),
            "BracketLeft" => "[".into(),
            "BracketRight" => "]".into(),
            "Minus" => "-".into(),
            "Equal" => "=".into(),
            "Backquote" => "`".into(),
            "Space" => "Space".into(),
            c if c.starts_with('F') && c[1..].parse::<u8>().is_ok() => c.into(),
            _ => return None,
        }
    };
    let mut parts = Vec::new();
    if ev.ctrl_key() {
        parts.push("Ctrl");
    }
    if ev.alt_key() {
        parts.push("Alt");
    }
    if ev.shift_key() {
        parts.push("Shift");
    }
    if ev.meta_key() {
        parts.push("Win");
    }
    // A global shortcut needs at least one of Ctrl / Alt / Win.
    if !(ev.ctrl_key() || ev.alt_key() || ev.meta_key()) {
        return None;
    }
    let mut s = parts.join("+");
    s.push('+');
    s.push_str(&key);
    Some(s)
}

#[component]
fn SettingRow(label: &'static str, help: &'static str, checked: RwSignal<bool>) -> impl IntoView {
    view! {
        <div class="settings__row">
            <div class="settings__row-text">
                <span class="settings__row-label">{label}</span>
                <span class="t-small settings__help">{help}</span>
            </div>
            <Toggle label=label checked=checked/>
        </div>
    }
}

#[component]
pub fn SettingsScreen() -> impl IntoView {
    let app = use_app();
    let cur = app.settings.get_untracked();
    let safe = RwSignal::new(cur.safe_mode);
    let backup = RwSignal::new(cur.backup_before_write);
    let reduce = RwSignal::new(cur.reduce_transparency);
    let trace = RwSignal::new(cur.trace_logging);
    let shortcut = RwSignal::new(cur.overlay_shortcut.clone());
    let capturing = RwSignal::new(false);
    let include_macros = RwSignal::new(false);

    // Keep the local signals in step if settings load after the screen opens.
    Effect::new(move |_| {
        let s = app.settings.get();
        safe.set(s.safe_mode);
        backup.set(s.backup_before_write);
        reduce.set(s.reduce_transparency);
        trace.set(s.trace_logging);
        shortcut.set(s.overlay_shortcut);
    });

    // Save whenever a control changes.
    Effect::new(move |prev: Option<()>| {
        let next = Settings {
            safe_mode: safe.get(),
            backup_before_write: backup.get(),
            overlay_shortcut: shortcut.get(),
            reduce_transparency: reduce.get(),
            trace_logging: trace.get(),
        };
        if prev.is_none() || next == app.settings.get_untracked() {
            return;
        }
        app.settings.set(next.clone());
        spawn_local(async move {
            match app.backend().settings_set(next).await {
                Ok(s) => app.settings.set(s),
                Err(e) => app.error(&e),
            }
        });
    });

    let keys = window_event_listener(leptos::ev::keydown, move |ev| {
        if !capturing.get_untracked() {
            return;
        }
        ev.prevent_default();
        if ev.key() == "Escape" {
            capturing.set(false);
            return;
        }
        if let Some(s) = shortcut_from(&ev) {
            capturing.set(false);
            shortcut.set(Some(s));
        }
    });
    on_cleanup(move || keys.remove());

    let device = move || {
        let st = app.status.get();
        let fp = match &st {
            ConnectionStatus::Wired(f) | ConnectionStatus::Dongle(f) => Some(f.clone()),
            _ => None,
        };
        match fp {
            None => view! {
                <p class="t-small">{match st {
                    ConnectionStatus::Unsupported { product, reason } => format!("{product} is plugged in, but Raincheck can't change it: {reason}"),
                    ConnectionStatus::Connecting => "Connecting…".to_string(),
                    _ => "No keyboard connected. Plug in your Rainy75 to see its details.".to_string(),
                }}</p>
            }
            .into_any(),
            Some(f) => {
                let model = if f.product == raincheck_core::DeviceFingerprint::PRODUCT {
                    "Rainy75 Pro · Anodized Silver · US".to_string()
                } else {
                    f.product.clone()
                };
                let link = match f.link {
                    Link::Wired => "USB cable",
                    Link::Dongle => "2.4 GHz dongle (look only)",
                };
                view! {
                    <dl class="settings__dl">
                        <dt>"Model"</dt><dd>{model}</dd>
                        <dt>"Connected by"</dt><dd>{link}</dd>
                        <dt>"Protocol"</dt><dd>{format!("VIA v3 ({})", f.protocol)}</dd>
                        <dt>"Layers"</dt><dd>{f.layers}</dd>
                        <dt>"Macro slots"</dt><dd>{format!("{} · {} bytes", f.macro_count, f.macro_bytes)}</dd>
                        <dt>"USB ID"</dt><dd class="settings__mono">{format!("{:04X}:{:04X}", f.vid, f.pid)}</dd>
                    </dl>
                }
                .into_any()
            }
        }
    };

    let can_reset = move || app.status.get().can_write() && !safe.get();

    let save_diag = move |ev: leptos::ev::MouseEvent| {
        ev.prevent_default();
        let inc = include_macros.get_untracked();
        spawn_local(async move {
            match app.backend().save_diagnostics(inc).await {
                Ok(path) => app.toast(format!("Diagnostics saved to {path}")),
                Err(e) => app.error(&e),
            }
        });
    };

    let demo = app.backend.with_value(|b| matches!(b, Backend::Demo(_)));
    let unplugged = RwSignal::new(false);
    Effect::new(move |_| unplugged.set(!app.status.get().is_connected()));
    Effect::new(move |prev: Option<()>| {
        let u = unplugged.get();
        if prev.is_none() || u == !app.status.get_untracked().is_connected() {
            return;
        }
        if let Backend::Demo(d) = app.backend() {
            d.set_connected(!u);
        }
    });

    view! {
        <main class="glass-1 panel-main settings">
            <div>
                <h1 class="t-display">"Settings"</h1>
                <p class="t-body">"Your keyboard's details and how Raincheck behaves on this PC."</p>
            </div>
            <div class="settings__grid">
                <section class="settings__card">
                    <h2 class="t-title">"Your keyboard"</h2>
                    {device}
                    <div class="grow"></div>
                    <div class="settings__note">
                        "This app never updates firmware. Updates come from "
                        <a href="https://www.wobkey.com/pages/download" target="_blank" rel="noopener">"Wobkey's own updater"</a>
                        ", and only if something is wrong."
                    </div>
                    <div class="settings__danger">
                        <div class="settings__row-text">
                            <span class="settings__row-label">"Reset to Wobkey's defaults"</span>
                            <span class="t-small">"Puts keys or macros back to factory. A backup is saved first."</span>
                        </div>
                        <button type="button" class="btn settings__reset" disabled=move || !can_reset()
                            on:click=move |_| app.modal.set(Some(Modal::ResetKeymap))>"Keys…"</button>
                        <button type="button" class="btn settings__reset" disabled=move || !can_reset()
                            on:click=move |_| app.modal.set(Some(Modal::ResetMacros))>"Macros…"</button>
                    </div>
                </section>
                <section class="settings__card">
                    <h2 class="t-title">"App"</h2>
                    <SettingRow label="Safe mode" help="Look only. Raincheck never writes to the keyboard." checked=safe/>
                    <SettingRow label="Back up before every write" help="Saves a Backup profile in Documents\\Raincheck first." checked=backup/>
                    <SettingRow label="Reduce transparency" help="Flat panels instead of frosted glass. Faster on older PCs." checked=reduce/>
                    <SettingRow label="Detailed logging" help="Records USB traffic for bug reports. Leave off normally." checked=trace/>
                    <fieldset class="settings__fieldset">
                        <legend class="settings__row-label">"Overlay shortcut"</legend>
                        <span class="row">
                            {move || if capturing.get() {
                                view! { <span class="chip settings__capturing">"Press the new shortcut…"</span> }.into_any()
                            } else {
                                match shortcut.get() {
                                    Some(s) => view! { <KeyChip text=s.replace('+', " + ")/> }.into_any(),
                                    None => view! { <span class="t-small">"Off"</span> }.into_any(),
                                }
                            }}
                            <button type="button" class="btn btn--secondary btn--sm"
                                on:click=move |_| capturing.update(|c| *c = !*c)>
                                {move || if capturing.get() { "Cancel" } else { "Change" }}
                            </button>
                            {move || shortcut.get().is_some().then(|| view! {
                                <button type="button" class="btn btn--quiet btn--sm" on:click=move |_| shortcut.set(None)>"Turn off"</button>
                            })}
                        </span>
                        <span class="t-small settings__help">"Shows the Fn cheat sheet on top of any window."</span>
                    </fieldset>
                    {demo.then(|| view! {
                        <SettingRow label="Demo: unplug the keyboard" help="Pretend the cable is out. Ctrl+Shift+U does the same." checked=unplugged/>
                    })}
                    <div class="grow"></div>
                    <div class="settings__foot">
                        <span>{concat!("Raincheck ", env!("CARGO_PKG_VERSION"))}</span>
                        <span class="row">
                            <Checkbox label="Include macro text" checked=include_macros/>
                            <a href="#" on:click=save_diag>"Save diagnostics to a file"</a>
                        </span>
                    </div>
                </section>
            </div>
        </main>
    }
}
