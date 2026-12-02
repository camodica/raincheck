//! Connect screen, shown while no keyboard is plugged in. Workstream D owns
//! this file. Design: `Connect.dc.html`.

use crate::backend::Backend;
use crate::components::icons::{Icon, Svg};
use crate::components::keyboard::{KbMode, Keyboard};
use crate::components::primitives::{Alert, AlertTone, KeyChip};
use crate::state::{use_app, Screen};
use leptos::prelude::*;
use raincheck_core::ConnectionStatus;
use std::time::Duration;

#[component]
pub fn ConnectScreen() -> impl IntoView {
    let app = use_app();
    let looking = RwSignal::new(false);

    let connect = move |_| {
        looking.set(true);
        if let Backend::Demo(d) = app.backend() {
            d.set_connected(true);
        }
        app.refresh();
        set_timeout(move || looking.set(false), Duration::from_millis(3000));
    };

    let hint = move || match app.status.get() {
        ConnectionStatus::Connecting => "Found it. Reading your keyboard…".to_string(),
        ConnectionStatus::Wired(_) | ConnectionStatus::Dongle(_) => "Connected.".to_string(),
        _ if looking.get() => "Still looking. Check the cable and the Fn + Tab step.".to_string(),
        _ => "Looking for your Rainy75 on USB…".to_string(),
    };

    let unsupported = move || match app.status.get() {
        ConnectionStatus::Unsupported { product, reason } => Some(view! {
            <Alert tone=AlertTone::Caution>
                <Svg icon=Icon::Warning size=18/>
                <span><strong>{format!("{product} answered, but Raincheck can't change it.")}</strong>" "{reason}</span>
            </Alert>
        }),
        _ => None,
    };

    view! {
        <div class="connect">
            <main class="glass-1 connect__main">
                <div class="connect__kb">
                    <Keyboard mode=KbMode::Base u=31.0/>
                </div>
                <div>
                    <h1 class="t-display">"Plug in your Rainy75"</h1>
                    <p class="t-body connect__lede">"The app talks to your keyboard over the USB cable. Nothing changes on it until you say so."</p>
                </div>
                <ol class="connect__steps">
                    <li><span class="connect__num">"1"</span>"Connect the USB-C cable to your PC."</li>
                    <li><span class="connect__num">"2"</span><span>"Press "<KeyChip text="Fn + Tab"/>" to switch it to wired mode."</span></li>
                    <li><span class="connect__num">"3"</span>"Click Connect if Raincheck doesn't find it on its own."</li>
                </ol>
                {unsupported}
                <div class="row connect__cta">
                    <button type="button" class="btn btn--primary btn--lg" on:click=connect>
                        <Svg icon=Icon::Plug size=16/>"Connect keyboard"
                    </button>
                    <span class="t-small connect__hint" role="status">{hint}</span>
                </div>
            </main>
            <aside class="glass-2 connect__side">
                <div class="t-label">"What works where"</div>
                <div class="connect__mode">
                    <span class="connect__mode-name"><span class="connect__dot connect__dot--wired"></span>"Wired"</span>
                    <span class="t-small">"Everything: keys, macros, profiles."</span>
                </div>
                <div class="connect__mode">
                    <span class="connect__mode-name"><span class="connect__dot connect__dot--dongle"></span>"2.4 GHz dongle"</span>
                    <span class="t-small">"Look only. Raincheck can read your setup but won't change it over the dongle."</span>
                </div>
                <div class="connect__mode">
                    <span class="connect__mode-name"><span class="connect__dot"></span>"Bluetooth"</span>
                    <span class="t-small">"Can't be configured. Your Fn cheat sheet still works offline."</span>
                </div>
                <a href="#" class="connect__link" on:click=move |ev| { ev.prevent_default(); app.screen.set(Screen::FnSheet); }>"Open the Fn cheat sheet"</a>
            </aside>
        </div>
    }
}
