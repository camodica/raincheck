//! App header with custom title bar (decorations are off in Tauri).

use super::icons::{Icon, Svg};
use crate::state::{use_app, Screen};
use crate::tauri;
use leptos::prelude::*;
use raincheck_core::ConnectionStatus;

#[component]
pub fn Header() -> impl IntoView {
    let app = use_app();
    let status = move || {
        let s = app.status.get();
        let (class, text) = match &s {
            ConnectionStatus::Wired(_) => {
                ("pill pill--connected", "Rainy75 Pro · Wired".to_string())
            }
            ConnectionStatus::Dongle(_) => (
                "pill pill--caution",
                "Rainy75 Pro · 2.4 GHz · limited".to_string(),
            ),
            ConnectionStatus::Connecting => ("pill", "Connecting…".to_string()),
            ConnectionStatus::Disconnected => ("pill", "Not connected".to_string()),
            ConnectionStatus::Unsupported { product, .. } => {
                ("pill pill--caution", format!("{product} · not supported"))
            }
        };
        view! { <span class=class><span class="pill__dot"></span>{text}</span> }
    };
    let pending = move || {
        let n = app.queue.get().changes.len();
        (n > 0).then(|| {
            let label = if n == 1 {
                "1 change to write".to_string()
            } else {
                format!("{n} changes to write")
            };
            view! {
                <button type="button" class="pill pill--pending" style="border:none"
                    on:click=move |_| app.screen.set(Screen::Keymap)>
                    <span class="pill__dot"></span>{label}
                </button>
            }
        })
    };
    let demo = app.backend.with_value(|b| b.is_demo());

    view! {
        <header class="header" data-tauri-drag-region="">
            <div class="header__brand" data-tauri-drag-region="">
                <Svg icon=Icon::Cloud/>
                <span>"Raincheck"</span>
                {demo.then(|| view! { <span class="badge badge--info">"Demo"</span> })}
            </div>
            <nav class="header__nav" aria-label="Sections">
                {Screen::NAV.into_iter().map(|s| view! {
                    <button type="button" class="header__link"
                        aria-current=move || if app.screen.get() == s { "page" } else { "false" }
                        on:click=move |_| app.screen.set(s)>{s.label()}</button>
                }).collect_view()}
            </nav>
            <div class="header__right">
                {pending}
                {status}
                <button type="button" class="header__settings" aria-label="Settings" title="Settings"
                    aria-current=move || if app.screen.get() == Screen::Settings { "page" } else { "false" }
                    on:click=move |_| app.screen.set(Screen::Settings)>
                    <Svg icon=Icon::Settings/>
                </button>
                <div class="header__sep"></div>
                <button type="button" class="icon-btn" aria-label="Minimize" on:click=|_| tauri::window_action("minimize")><Svg icon=Icon::Minimize/></button>
                <button type="button" class="icon-btn" aria-label="Maximize" on:click=|_| tauri::window_action("toggleMaximize")><Svg icon=Icon::Maximize/></button>
                <button type="button" class="icon-btn" aria-label="Close" on:click=|_| tauri::window_action("close")><Svg icon=Icon::Close/></button>
            </div>
        </header>
    }
}
