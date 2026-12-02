//! The UI's view of the backend. Owned by the scaffold.
//!
//! `Backend::Tauri` calls the real commands; `Backend::Demo` runs entirely
//! in the browser (`trunk serve`, no Windows, no keyboard). Both expose the
//! same async methods, named after `raincheck_core::commands`.

use crate::demo::DemoBackend;
use crate::tauri;
use raincheck_core::{
    commands as c, profile::ProfileMeta, BackendEvent, ConnectionStatus, Keycode, LightingState,
    Macro, QueueView, RcError, RcResult, Settings, Snapshot, WriteReport,
};
use serde::Serialize;

#[derive(Clone)]
pub enum Backend {
    Tauri,
    Demo(DemoBackend),
}

#[derive(Serialize)]
struct NoArgs {}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SetKeyArgs<'a> {
    layer: u8,
    key_id: &'a str,
    code: Keycode,
}

impl Backend {
    /// Tauri when running in the app, demo otherwise (or with `?demo`).
    pub fn detect() -> Self {
        let force_demo = web_sys::window()
            .and_then(|w| w.location().search().ok())
            .is_some_and(|s| s.contains("demo"));
        if tauri::available() && !force_demo {
            Backend::Tauri
        } else {
            Backend::Demo(DemoBackend::new())
        }
    }

    pub fn is_demo(&self) -> bool {
        matches!(self, Backend::Demo(_))
    }

    pub fn subscribe(&self, f: impl Fn(BackendEvent) + Send + Sync + 'static) {
        match self {
            Backend::Tauri => tauri::listen(f),
            Backend::Demo(d) => d.subscribe(Box::new(f)),
        }
    }

    pub async fn status(&self) -> RcResult<ConnectionStatus> {
        match self {
            Backend::Tauri => tauri::call(c::STATUS, &NoArgs {}).await,
            Backend::Demo(d) => d.status(),
        }
    }

    pub async fn snapshot(&self) -> RcResult<Snapshot> {
        match self {
            Backend::Tauri => tauri::call(c::SNAPSHOT, &NoArgs {}).await,
            Backend::Demo(d) => d.snapshot(),
        }
    }

    pub async fn queue(&self) -> RcResult<QueueView> {
        match self {
            Backend::Tauri => tauri::call(c::QUEUE, &NoArgs {}).await,
            Backend::Demo(d) => d.queue(),
        }
    }

    pub async fn queue_set_key(
        &self,
        layer: u8,
        key_id: &str,
        code: Keycode,
    ) -> RcResult<QueueView> {
        match self {
            Backend::Tauri => {
                tauri::call(
                    c::QUEUE_SET_KEY,
                    &SetKeyArgs {
                        layer,
                        key_id,
                        code,
                    },
                )
                .await
            }
            Backend::Demo(d) => d.queue_set_key(layer, key_id, code),
        }
    }

    pub async fn queue_set_macros(&self, macros: Vec<Macro>) -> RcResult<QueueView> {
        #[derive(Serialize)]
        struct A {
            macros: Vec<Macro>,
        }
        match self {
            Backend::Tauri => tauri::call(c::QUEUE_SET_MACROS, &A { macros }).await,
            Backend::Demo(d) => d.queue_set_macros(macros),
        }
    }

    pub async fn queue_undo(&self, id: u64) -> RcResult<QueueView> {
        #[derive(Serialize)]
        struct A {
            id: u64,
        }
        match self {
            Backend::Tauri => tauri::call(c::QUEUE_UNDO, &A { id }).await,
            Backend::Demo(d) => d.queue_undo(id),
        }
    }

    pub async fn queue_discard(&self) -> RcResult<QueueView> {
        match self {
            Backend::Tauri => tauri::call(c::QUEUE_DISCARD, &NoArgs {}).await,
            Backend::Demo(d) => d.queue_discard(),
        }
    }

    pub async fn write(&self, backup: bool) -> RcResult<WriteReport> {
        #[derive(Serialize)]
        struct A {
            backup: bool,
        }
        match self {
            Backend::Tauri => tauri::call(c::WRITE, &A { backup }).await,
            Backend::Demo(d) => d.write(backup),
        }
    }

    pub async fn reset_keymap(&self) -> RcResult<WriteReport> {
        match self {
            Backend::Tauri => tauri::call(c::RESET_KEYMAP, &NoArgs {}).await,
            Backend::Demo(d) => d.reset_keymap(),
        }
    }

    pub async fn reset_macros(&self) -> RcResult<WriteReport> {
        match self {
            Backend::Tauri => tauri::call(c::RESET_MACROS, &NoArgs {}).await,
            Backend::Demo(d) => d.reset_macros(),
        }
    }

    pub async fn profiles_list(&self) -> RcResult<Vec<ProfileMeta>> {
        match self {
            Backend::Tauri => tauri::call(c::PROFILES_LIST, &NoArgs {}).await,
            Backend::Demo(d) => d.profiles_list(),
        }
    }

    pub async fn profile_save(&self, name: &str) -> RcResult<ProfileMeta> {
        #[derive(Serialize)]
        struct A<'a> {
            name: &'a str,
        }
        match self {
            Backend::Tauri => tauri::call(c::PROFILE_SAVE, &A { name }).await,
            Backend::Demo(d) => d.profile_save(name),
        }
    }

    pub async fn profile_load(&self, name: &str) -> RcResult<QueueView> {
        #[derive(Serialize)]
        struct A<'a> {
            name: &'a str,
        }
        match self {
            Backend::Tauri => tauri::call(c::PROFILE_LOAD, &A { name }).await,
            Backend::Demo(d) => d.profile_load(name),
        }
    }

    pub async fn profile_delete(&self, name: &str) -> RcResult<()> {
        #[derive(Serialize)]
        struct A<'a> {
            name: &'a str,
        }
        match self {
            Backend::Tauri => tauri::call(c::PROFILE_DELETE, &A { name }).await,
            Backend::Demo(d) => d.profile_delete(name),
        }
    }

    pub async fn profile_import(&self, path: &str) -> RcResult<ProfileMeta> {
        #[derive(Serialize)]
        struct A<'a> {
            path: &'a str,
        }
        match self {
            Backend::Tauri => tauri::call(c::PROFILE_IMPORT, &A { path }).await,
            Backend::Demo(d) => d.profile_import(path),
        }
    }

    pub async fn profile_export(&self, name: &str, path: &str) -> RcResult<()> {
        #[derive(Serialize)]
        struct A<'a> {
            name: &'a str,
            path: &'a str,
        }
        match self {
            Backend::Tauri => tauri::call(c::PROFILE_EXPORT, &A { name, path }).await,
            Backend::Demo(d) => d.profile_export(name, path),
        }
    }

    pub async fn lighting(&self) -> RcResult<LightingState> {
        match self {
            Backend::Tauri => tauri::call(c::LIGHTING, &NoArgs {}).await,
            Backend::Demo(d) => d.lighting(),
        }
    }

    pub async fn settings(&self) -> RcResult<Settings> {
        match self {
            Backend::Tauri => tauri::call(c::SETTINGS, &NoArgs {}).await,
            Backend::Demo(d) => d.settings(),
        }
    }

    pub async fn settings_set(&self, settings: Settings) -> RcResult<Settings> {
        #[derive(Serialize)]
        struct A {
            settings: Settings,
        }
        match self {
            Backend::Tauri => tauri::call(c::SETTINGS_SET, &A { settings }).await,
            Backend::Demo(d) => d.settings_set(settings),
        }
    }

    pub async fn save_diagnostics(&self, include_macros: bool) -> RcResult<String> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct A {
            include_macros: bool,
        }
        match self {
            Backend::Tauri => tauri::call(c::SAVE_DIAGNOSTICS, &A { include_macros }).await,
            Backend::Demo(d) => d.save_diagnostics(include_macros),
        }
    }

    /// Show or hide the always-on-top Fn overlay window. The demo has no
    /// second window, so it reports that instead.
    pub async fn overlay_toggle(&self) -> RcResult<()> {
        match self {
            Backend::Tauri => tauri::call(c::OVERLAY_TOGGLE, &NoArgs {}).await,
            Backend::Demo(_) => Err(RcError::Io(
                "The overlay only works in the desktop app, not the demo.".into(),
            )),
        }
    }

    pub async fn notices(&self) -> RcResult<raincheck_core::Notices> {
        match self {
            Backend::Tauri => tauri::call(c::NOTICES, &NoArgs {}).await,
            Backend::Demo(_) => Ok(raincheck_core::Notices::default()),
        }
    }

    pub async fn restore_latest_backup(&self) -> RcResult<QueueView> {
        match self {
            Backend::Tauri => tauri::call(c::RESTORE_LATEST_BACKUP, &NoArgs {}).await,
            Backend::Demo(_) => Err(raincheck_core::RcError::Profile(
                "Backups aren't available in the demo.".into(),
            )),
        }
    }

    pub async fn dismiss_reapplied(&self) -> RcResult<()> {
        match self {
            Backend::Tauri => tauri::call(c::DISMISS_REAPPLIED, &NoArgs {}).await,
            Backend::Demo(_) => Ok(()),
        }
    }
}
