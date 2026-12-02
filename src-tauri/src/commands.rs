//! Tauri commands. Names must match `raincheck_core::commands`.
//! SCAFFOLD: bodies return `NotImplemented` until workstream B fills them.

use crate::state::AppState;
use raincheck_core::{
    profile::ProfileMeta, ConnectionStatus, Keycode, LightingState, Macro, QueueView, RcError,
    RcResult, Settings, Snapshot, WriteReport,
};
use tauri::State;

fn todo<T>(what: &str) -> RcResult<T> {
    Err(RcError::NotImplemented(what.into()))
}

#[tauri::command]
pub fn status(state: State<'_, AppState>) -> RcResult<ConnectionStatus> {
    Ok(state
        .status
        .lock()
        .map_err(|e| RcError::Io(e.to_string()))?
        .clone())
}

#[tauri::command]
pub fn snapshot() -> RcResult<Snapshot> {
    todo("snapshot")
}

#[tauri::command]
pub fn queue(state: State<'_, AppState>) -> RcResult<QueueView> {
    let q = state.queue.lock().map_err(|e| RcError::Io(e.to_string()))?;
    Ok(QueueView {
        changes: q.changes.clone(),
    })
}

#[tauri::command]
pub fn queue_set_key(layer: u8, key_id: String, code: Keycode) -> RcResult<QueueView> {
    let _ = (layer, key_id, code);
    todo("queue_set_key")
}

#[tauri::command]
pub fn queue_set_macros(macros: Vec<Macro>) -> RcResult<QueueView> {
    let _ = macros;
    todo("queue_set_macros")
}

#[tauri::command]
pub fn queue_undo(id: u64) -> RcResult<QueueView> {
    let _ = id;
    todo("queue_undo")
}

#[tauri::command]
pub fn queue_discard() -> RcResult<QueueView> {
    todo("queue_discard")
}

#[tauri::command]
pub fn write(backup: bool) -> RcResult<WriteReport> {
    let _ = backup;
    todo("write")
}

#[tauri::command]
pub fn reset_keymap() -> RcResult<WriteReport> {
    todo("reset_keymap")
}

#[tauri::command]
pub fn reset_macros() -> RcResult<WriteReport> {
    todo("reset_macros")
}

#[tauri::command]
pub fn profiles_list() -> RcResult<Vec<ProfileMeta>> {
    todo("profiles_list")
}

#[tauri::command]
pub fn profile_save(name: String) -> RcResult<ProfileMeta> {
    let _ = name;
    todo("profile_save")
}

#[tauri::command]
pub fn profile_load(name: String) -> RcResult<QueueView> {
    let _ = name;
    todo("profile_load")
}

#[tauri::command]
pub fn profile_delete(name: String) -> RcResult<()> {
    let _ = name;
    todo("profile_delete")
}

#[tauri::command]
pub fn profile_import(path: String) -> RcResult<ProfileMeta> {
    let _ = path;
    todo("profile_import")
}

#[tauri::command]
pub fn profile_export(name: String, path: String) -> RcResult<()> {
    let _ = (name, path);
    todo("profile_export")
}

#[tauri::command]
pub fn lighting() -> RcResult<LightingState> {
    todo("lighting")
}

#[tauri::command]
pub fn settings(state: State<'_, AppState>) -> RcResult<Settings> {
    Ok(state
        .settings
        .lock()
        .map_err(|e| RcError::Io(e.to_string()))?
        .clone())
}

#[tauri::command]
pub fn settings_set(state: State<'_, AppState>, settings: Settings) -> RcResult<Settings> {
    *state
        .settings
        .lock()
        .map_err(|e| RcError::Io(e.to_string()))? = settings.clone();
    Ok(settings)
}

#[tauri::command]
pub fn save_diagnostics(include_macros: bool) -> RcResult<String> {
    let _ = include_macros;
    todo("save_diagnostics")
}
