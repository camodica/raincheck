//! 20px line icons, 1.75 stroke, round caps (Foundations > Icons).

use leptos::prelude::*;

// The full icon set from Foundations, used or not.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Cloud,
    Settings,
    Minimize,
    Maximize,
    Close,
    Plus,
    More,
    Drag,
    Record,
    Undo,
    Write,
    Search,
    Plug,
    Sun,
    Keyboard,
    Bolt,
    Check,
    Warning,
}

fn paths(i: Icon) -> impl IntoView {
    match i {
        Icon::Cloud => view! { <path d="M7 15a4 4 0 0 1-.6-7.95A5.5 5.5 0 0 1 17 6.5a4 4 0 0 1 .5 8.5z"/><path d="M9 18l-1 2M13 18l-1 2M17 18l-1 2"/> }.into_any(),
        Icon::Settings => view! { <path d="M4 6h10M18 6h2M4 12h4M12 12h8M4 18h12"/><circle cx="16" cy="6" r="2"/><circle cx="10" cy="12" r="2"/><circle cx="18" cy="18" r="2"/> }.into_any(),
        Icon::Minimize => view! { <path d="M5 12h14"/> }.into_any(),
        Icon::Maximize => view! { <rect x="5" y="5" width="14" height="14" rx="2"/> }.into_any(),
        Icon::Close => view! { <path d="M6 6l12 12M18 6L6 18"/> }.into_any(),
        Icon::Plus => view! { <path d="M12 5v14M5 12h14"/> }.into_any(),
        Icon::More => view! { <circle cx="5" cy="12" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="19" cy="12" r="1.2"/> }.into_any(),
        Icon::Drag => view! { <circle cx="9" cy="6" r="1"/><circle cx="15" cy="6" r="1"/><circle cx="9" cy="12" r="1"/><circle cx="15" cy="12" r="1"/><circle cx="9" cy="18" r="1"/><circle cx="15" cy="18" r="1"/> }.into_any(),
        Icon::Record => view! { <circle cx="12" cy="12" r="5" fill="currentColor" stroke="none"/> }.into_any(),
        Icon::Undo => view! { <path d="M9 14L4 9l5-5"/><path d="M4 9h11a5 5 0 0 1 0 10h-3"/> }.into_any(),
        Icon::Write => view! { <path d="M12 3v12M7 10l5 5 5-5M5 21h14"/> }.into_any(),
        Icon::Search => view! { <circle cx="11" cy="11" r="7"/><path d="M20 20l-4-4"/> }.into_any(),
        Icon::Plug => view! { <path d="M9 2v6M15 2v6M6 8h12v4a6 6 0 0 1-12 0zM12 18v4"/> }.into_any(),
        Icon::Sun => view! { <circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/> }.into_any(),
        Icon::Keyboard => view! { <rect x="2" y="6" width="20" height="12" rx="2"/><path d="M6 10h.01M10 10h.01M14 10h.01M18 10h.01M7 14h10"/> }.into_any(),
        Icon::Bolt => view! { <path d="M13 2L4 14h7l-1 8 9-12h-7l1-8z"/> }.into_any(),
        Icon::Check => view! { <path d="M5 12l5 5L20 7"/> }.into_any(),
        Icon::Warning => view! { <path d="M12 3L2 20h20z"/><path d="M12 10v4M12 17h.01"/> }.into_any(),
    }
}

/// An inline SVG icon. Size comes from CSS (20px by default).
#[component]
pub fn Svg(icon: Icon, #[prop(optional)] size: Option<u32>) -> impl IntoView {
    let s = size.unwrap_or(20).to_string();
    view! {
        <svg aria-hidden="true" width=s.clone() height=s viewBox="0 0 24 24" fill="none" stroke="currentColor"
            stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
            {paths(icon)}
        </svg>
    }
}
