//! App-wide reactive state, provided as context. Owned by the scaffold.

use crate::backend::Backend;
use leptos::prelude::*;
use leptos::task::spawn_local;
use raincheck_core::{ConnectionStatus, QueueView, RcError, Settings, Snapshot};

/// Screens reachable from the header. "Routes" for the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Connect,
    Keymap,
    FnSheet,
    Macros,
    Lighting,
    Profiles,
    Settings,
}

impl Screen {
    /// Header nav order (Settings and Connect are reached elsewhere).
    pub const NAV: [Screen; 5] = [
        Screen::Keymap,
        Screen::FnSheet,
        Screen::Macros,
        Screen::Lighting,
        Screen::Profiles,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Screen::Connect => "Connect",
            Screen::Keymap => "Keymap",
            Screen::FnSheet => "Fn cheat sheet",
            Screen::Macros => "Macros",
            Screen::Lighting => "Lighting",
            Screen::Profiles => "Profiles",
            Screen::Settings => "Settings",
        }
    }
}

/// Modals. Only one is open at a time.
#[derive(Clone, Debug, PartialEq)]
pub enum Modal {
    /// Change a key: (layer, key id).
    KeyPicker {
        layer: u8,
        key_id: &'static str,
    },
    WriteConfirm,
    ResetKeymap,
    ResetMacros,
}

#[derive(Clone, Copy)]
pub struct AppState {
    pub screen: RwSignal<Screen>,
    pub status: RwSignal<ConnectionStatus>,
    pub snapshot: RwSignal<Option<Snapshot>>,
    pub queue: RwSignal<QueueView>,
    pub settings: RwSignal<Settings>,
    /// Keymap screen: current layer 0..=3.
    pub layer: RwSignal<u8>,
    /// Keymap screen: selected physical key id.
    pub selected_key: RwSignal<Option<&'static str>>,
    pub modal: RwSignal<Option<Modal>>,
    pub toast: RwSignal<Option<String>>,
    pub backend: StoredValue<Backend>,
}

impl AppState {
    pub fn new(backend: Backend) -> Self {
        Self {
            screen: RwSignal::new(Screen::Connect),
            status: RwSignal::new(ConnectionStatus::Disconnected),
            snapshot: RwSignal::new(None),
            queue: RwSignal::new(QueueView::default()),
            settings: RwSignal::new(Settings::default()),
            layer: RwSignal::new(0),
            selected_key: RwSignal::new(Some("Caps")),
            modal: RwSignal::new(None),
            toast: RwSignal::new(None),
            backend: StoredValue::new(backend),
        }
    }

    pub fn backend(&self) -> Backend {
        self.backend.get_value()
    }

    /// Show a toast for a few seconds.
    pub fn toast(&self, msg: impl Into<String>) {
        let msg = msg.into();
        self.toast.set(Some(msg.clone()));
        let t = self.toast;
        set_timeout(
            move || {
                if t.get_untracked().as_deref() == Some(msg.as_str()) {
                    t.set(None);
                }
            },
            std::time::Duration::from_millis(3200),
        );
    }

    /// Show an error as a toast in plain language.
    pub fn error(&self, e: &RcError) {
        self.toast(e.to_string());
    }

    /// Reload status, snapshot, queue and settings from the backend.
    pub fn refresh(&self) {
        let s = *self;
        spawn_local(async move {
            let b = s.backend();
            if let Ok(st) = b.status().await {
                if st.is_connected() && s.screen.get_untracked() == Screen::Connect {
                    s.screen.set(Screen::Keymap);
                }
                s.status.set(st);
            }
            if let Ok(snap) = b.snapshot().await {
                s.snapshot.set(Some(snap));
            }
            if let Ok(q) = b.queue().await {
                s.queue.set(q);
            }
            if let Ok(cfg) = b.settings().await {
                s.settings.set(cfg);
            }
        });
    }
}

pub fn use_app() -> AppState {
    expect_context::<AppState>()
}
