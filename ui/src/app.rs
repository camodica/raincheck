//! App shell: sky, header, current screen, modals, toast.

use crate::backend::Backend;
use crate::components::header::Header;
use crate::components::notices::NoticeBar;
use crate::screens;
use crate::state::{AppState, Modal, Screen};
use leptos::prelude::*;
use raincheck_core::BackendEvent;

#[component]
pub fn App() -> impl IntoView {
    let backend = Backend::detect();
    let app = AppState::new(backend.clone());
    provide_context(app);
    screens::install_demo_shortcuts(app);

    backend.subscribe(move |ev| match ev {
        BackendEvent::Connection(st) => {
            if !st.is_connected()
                && app.screen.get_untracked() == Screen::Keymap
                && app.queue.get_untracked().changes.is_empty()
            {
                app.screen.set(Screen::Connect);
            }
            app.status.set(st);
            app.refresh();
        }
        BackendEvent::Snapshot(s) => app.snapshot.set(Some(*s)),
        BackendEvent::Queue(q) => app.queue.set(q),
        BackendEvent::WriteProgress { .. } => {}
    });
    app.refresh();

    Effect::new(move |_| {
        let reduce = app.settings.get().reduce_transparency;
        if let Some(root) = document().document_element() {
            let _ = root.set_attribute(
                "data-reduce-transparency",
                if reduce { "true" } else { "false" },
            );
        }
    });

    // The Tauri overlay window loads `index.html?overlay`: Fn sheet only.
    let overlay = web_sys::window()
        .and_then(|w| w.location().search().ok())
        .is_some_and(|q| q.contains("overlay"));
    if overlay {
        if let Some(root) = document().document_element() {
            let _ = root.set_attribute("data-overlay", "true");
        }
        return view! { <screens::fnsheet::FnOverlay/> }.into_any();
    }

    view! {
        <div class="app" data-tauri-drag-region="">
            <div class="app__cloud app__cloud--a" aria-hidden="true"></div>
            <div class="app__cloud app__cloud--b" aria-hidden="true"></div>
            <div class="app__cloud app__cloud--c" aria-hidden="true"></div>
            <div class="app__body" data-tauri-drag-region="">
                <Header/>
                <NoticeBar/>
                <div class="app__screen">
                    {move || match app.screen.get() {
                        Screen::Connect => screens::connect::ConnectScreen().into_any(),
                        Screen::Keymap => screens::keymap::KeymapScreen().into_any(),
                        Screen::FnSheet => screens::fnsheet::FnSheetScreen().into_any(),
                        Screen::Macros => screens::macros::MacrosScreen().into_any(),
                        Screen::Lighting => screens::lighting::LightingScreen().into_any(),
                        Screen::Profiles => screens::profiles::ProfilesScreen().into_any(),
                        Screen::Settings => screens::settings::SettingsScreen().into_any(),
                    }}
                </div>
            </div>
            {move || app.modal.get().map(|m| match m {
                Modal::KeyPicker { layer, key_id } => screens::keymap::KeyPicker(screens::keymap::KeyPickerProps { layer, key_id }).into_any(),
                Modal::WriteConfirm => screens::keymap::WriteConfirm().into_any(),
                Modal::ResetKeymap => screens::keymap::ResetConfirm(screens::keymap::ResetConfirmProps { macros: false }).into_any(),
                Modal::ResetMacros => screens::keymap::ResetConfirm(screens::keymap::ResetConfirmProps { macros: true }).into_any(),
            })}
            {move || app.toast.get().map(|t| view! { <div class="toast" role="status">{t}</div> })}
        </div>
    }
    .into_any()
}
