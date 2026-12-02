//! Tauri backend. Workstream B owns this crate.
//!
//! Every command name comes from `raincheck_core::commands`, and every
//! argument/return type from `raincheck_core`. Events go out on
//! `raincheck_core::EVENT_NAME` as `BackendEvent`.

mod commands;
mod state;

pub fn run() {
    tauri::Builder::default()
        .manage(state::AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::status,
            commands::snapshot,
            commands::queue,
            commands::queue_set_key,
            commands::queue_set_macros,
            commands::queue_undo,
            commands::queue_discard,
            commands::write,
            commands::reset_keymap,
            commands::reset_macros,
            commands::profiles_list,
            commands::profile_save,
            commands::profile_load,
            commands::profile_delete,
            commands::profile_import,
            commands::profile_export,
            commands::lighting,
            commands::settings,
            commands::settings_set,
            commands::save_diagnostics,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Raincheck");
}
