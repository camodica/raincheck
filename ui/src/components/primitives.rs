//! Primitives from the Primitives board. Styles live in components.css.

use super::icons::{Icon, Svg};
use leptos::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Variant {
    #[default]
    Primary,
    Secondary,
    Quiet,
    Danger,
    Dark,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Size {
    Small,
    #[default]
    Default,
    Large,
}

/// Button. `on_click` is optional so a button can live inside a form.
#[component]
pub fn Button(
    #[prop(optional)] variant: Variant,
    #[prop(optional)] size: Size,
    #[prop(optional)] icon: Option<Icon>,
    #[prop(optional)] block: bool,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(optional, into)] on_click: Option<Callback<()>>,
    children: Children,
) -> impl IntoView {
    let mut class = String::from("btn");
    class.push_str(match variant {
        Variant::Primary => " btn--primary",
        Variant::Secondary => " btn--secondary",
        Variant::Quiet => " btn--quiet",
        Variant::Danger => " btn--danger",
        Variant::Dark => " btn--dark",
    });
    class.push_str(match size {
        Size::Small => " btn--sm",
        Size::Default => "",
        Size::Large => " btn--lg",
    });
    if block {
        class.push_str(" btn--block");
    }
    view! {
        <button type="button" class=class disabled=move || disabled.get()
            on:click=move |_| if let Some(cb) = on_click { cb.run(()) }>
            {icon.map(|i| view! { <Svg icon=i/> })}
            {children()}
        </button>
    }
}

/// Square icon-only button with a required accessible label.
#[component]
pub fn IconButton(
    icon: Icon,
    label: &'static str,
    #[prop(optional)] small: bool,
    #[prop(optional, into)] on_click: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <button type="button" class=if small { "icon-btn icon-btn--sm" } else { "icon-btn" } aria-label=label title=label
            on:click=move |_| if let Some(cb) = on_click { cb.run(()) }>
            <Svg icon=icon/>
        </button>
    }
}

/// Segmented control (tabs). `options` are labels; value is the index.
#[component]
pub fn Segmented(
    options: Vec<&'static str>,
    value: RwSignal<usize>,
    #[prop(optional)] label: &'static str,
) -> impl IntoView {
    view! {
        <div class="seg" role="tablist" aria-label=label>
            {options.into_iter().enumerate().map(|(i, o)| view! {
                <button type="button" role="tab" class="seg__item"
                    aria-selected=move || (value.get() == i).to_string()
                    on:click=move |_| value.set(i)>{o}</button>
            }).collect_view()}
        </div>
    }
}

/// Filter chip (pressable pill).
#[component]
pub fn Filter(
    label: String,
    #[prop(into)] pressed: Signal<bool>,
    on_click: Callback<()>,
) -> impl IntoView {
    view! {
        <button type="button" class="filter" aria-pressed=move || pressed.get().to_string()
            on:click=move |_| on_click.run(())>{label}</button>
    }
}

/// Monospace key chip, e.g. "Fn + Tab".
#[component]
pub fn KeyChip(#[prop(into)] text: String, #[prop(optional)] plain: bool) -> impl IntoView {
    view! { <span class=if plain { "chip chip--plain" } else { "chip" }>{text}</span> }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PillTone {
    Connected,
    Caution,
    Offline,
    Pending,
}

/// Status pill with a dot.
#[component]
pub fn Pill(tone: PillTone, #[prop(into)] text: Signal<String>) -> impl IntoView {
    let class = match tone {
        PillTone::Connected => "pill pill--connected",
        PillTone::Caution => "pill pill--caution",
        PillTone::Offline => "pill",
        PillTone::Pending => "pill pill--pending",
    };
    view! { <span class=class><span class="pill__dot"></span>{move || text.get()}</span> }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlertTone {
    Caution,
    Info,
    Danger,
}

#[component]
pub fn Alert(tone: AlertTone, children: Children) -> impl IntoView {
    let class = match tone {
        AlertTone::Caution => "alert alert--caution",
        AlertTone::Info => "alert alert--info",
        AlertTone::Danger => "alert alert--danger",
    };
    view! { <div class=class role="alert">{children()}</div> }
}

/// Labelled checkbox.
#[component]
pub fn Checkbox(#[prop(into)] label: String, checked: RwSignal<bool>) -> impl IntoView {
    view! {
        <label class="check">
            <input type="checkbox" prop:checked=move || checked.get()
                on:change=move |ev| checked.set(event_target_checked(&ev))/>
            {label}
        </label>
    }
}

/// On/off switch.
#[component]
pub fn Toggle(label: &'static str, checked: RwSignal<bool>) -> impl IntoView {
    view! {
        <button type="button" class="toggle" role="switch" aria-label=label
            aria-checked=move || checked.get().to_string()
            on:click=move |_| checked.update(|c| *c = !*c)></button>
    }
}

/// Search box with the search icon.
#[component]
pub fn SearchBox(#[prop(into)] placeholder: String, value: RwSignal<String>) -> impl IntoView {
    let ph = placeholder.clone();
    view! {
        <label class="search">
            <Svg icon=Icon::Search size=16/>
            <input type="search" placeholder=placeholder aria-label=ph
                prop:value=move || value.get()
                on:input=move |ev| value.set(event_target_value(&ev))/>
        </label>
    }
}

/// Modal shell: scrim + Glass 3 card. Close on scrim click or Escape is
/// left to the caller via `on_close`.
#[component]
pub fn ModalShell(
    #[prop(into)] title: String,
    #[prop(optional, into)] subtitle: Option<String>,
    #[prop(optional)] wide: bool,
    on_close: Callback<()>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="scrim" on:click=move |_| on_close.run(())
            on:keydown=move |ev: web_sys::KeyboardEvent| if ev.key() == "Escape" { on_close.run(()) }>
            <div class=if wide { "modal modal--wide glass-3" } else { "modal glass-3" } role="dialog" aria-modal="true"
                on:click=|ev| ev.stop_propagation()>
                <div class="modal__head">
                    <div>
                        <h2 class="t-title">{title}</h2>
                        {subtitle.map(|s| view! { <p class="t-small">{s}</p> })}
                    </div>
                    <IconButton icon=Icon::Close label="Close" on_click=on_close/>
                </div>
                {children()}
            </div>
        </div>
    }
}

/// A "not built yet" panel used by scaffold placeholders.
#[component]
pub fn Placeholder(#[prop(into)] title: String, #[prop(into)] note: String) -> impl IntoView {
    view! {
        <main class="glass-1 panel-main">
            <h1 class="t-display">{title}</h1>
            <div class="placeholder"><p class="t-body">{note}</p></div>
        </main>
    }
}
