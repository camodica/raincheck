//! Tauri commands. Names match `raincheck_core::commands`.

use crate::diagnostics::{self, DeviceInfo};
use crate::profiles;
use crate::state::{emit, AppState};
use raincheck_core::{
    profile::ProfileMeta, BackendEvent, ChangeQueue, ConnectionStatus, Keycode, LightingState,
    Macro, QueueView, RcError, RcResult, Settings, Snapshot, WriteReport, LAYERS,
};
use raincheck_device::IoCtx;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State};

#[tauri::command]
pub fn status(state: State<'_, AppState>) -> RcResult<ConnectionStatus> {
    Ok(state.status())
}

/// The base snapshot: what is on the board as last read.
#[tauri::command]
pub fn snapshot(state: State<'_, AppState>) -> RcResult<Snapshot> {
    state.queue().base.clone().ok_or(RcError::NotConnected)
}

#[tauri::command]
pub fn queue(state: State<'_, AppState>) -> RcResult<QueueView> {
    Ok(state.view())
}

#[tauri::command]
pub fn queue_set_key(
    app: AppHandle,
    state: State<'_, AppState>,
    layer: u8,
    key_id: String,
    code: Keycode,
) -> RcResult<QueueView> {
    if layer as usize >= LAYERS || raincheck_core::layout::key(&key_id).is_none() {
        return Err(RcError::Io(format!(
            "unknown key {key_id} on layer {layer}"
        )));
    }
    if code.is_dangerous() {
        return Err(RcError::Profile(
            "That key could reset the keyboard, so Raincheck won't put it on a key.".into(),
        ));
    }
    state.edit_queue(&app, |q| {
        if q.base.is_none() {
            return Err(RcError::NotConnected);
        }
        q.set_key(layer, &key_id, code);
        Ok(())
    })
}

#[tauri::command]
pub fn queue_set_macros(
    app: AppHandle,
    state: State<'_, AppState>,
    macros: Vec<Macro>,
) -> RcResult<QueueView> {
    raincheck_core::macros::encode(&macros).map_err(|e| RcError::Profile(e.to_string()))?;
    state.edit_queue(&app, |q| {
        if q.base.is_none() {
            return Err(RcError::NotConnected);
        }
        q.set_macros(macros);
        Ok(())
    })
}

#[tauri::command]
pub fn queue_undo(app: AppHandle, state: State<'_, AppState>, id: u64) -> RcResult<QueueView> {
    state.edit_queue(&app, |q| {
        q.undo(id);
        Ok(())
    })
}

#[tauri::command]
pub fn queue_discard(app: AppHandle, state: State<'_, AppState>) -> RcResult<QueueView> {
    state.edit_queue(&app, |q| {
        q.discard();
        Ok(())
    })
}

/// Checks shared by write and the resets.
fn writable(state: &AppState) -> RcResult<()> {
    if state.settings().safe_mode {
        return Err(RcError::ReadOnly);
    }
    let s = state.status();
    if !s.is_connected() {
        return Err(RcError::NotConnected);
    }
    if !s.can_write() {
        return Err(RcError::ReadOnly);
    }
    Ok(())
}

/// Result of a write or reset job on the I/O thread.
struct Outcome {
    queue: Option<ChangeQueue>,
    result: RcResult<WriteReport>,
    fresh: Option<Snapshot>,
}

fn finish(app: &AppHandle, state: &AppState, out: Outcome) -> RcResult<WriteReport> {
    if let Some(q) = out.queue {
        let mut q = q;
        // The board is the truth: the fresh read becomes the base, and
        // whatever didn't land stays queued on top of it.
        if let Some(f) = out.fresh.clone() {
            q.base = Some(f);
        }
        *state.queue() = q;
    }
    if let Some(f) = out.fresh {
        // adopt_snapshot persists and emits Snapshot + Queue.
        state.adopt_snapshot(app, f);
    } else {
        let q = state.queue();
        crate::store::save_queue(&state.paths, &q);
        let view = QueueView {
            changes: q.changes.clone(),
        };
        drop(q);
        emit(app, BackendEvent::Queue(view));
    }
    out.result
}

fn backup_fn(
    paths: crate::store::Paths,
    enabled: bool,
) -> impl FnMut(&Snapshot) -> Result<Option<String>, String> {
    move |snap| {
        if !enabled {
            return Ok(None);
        }
        profiles::write_backup(&paths, snap)
            .map(Some)
            .map_err(|e| e.to_string())
    }
}

#[tauri::command]
pub async fn write(
    app: AppHandle,
    state: State<'_, AppState>,
    backup: bool,
) -> RcResult<WriteReport> {
    writable(&state)?;
    let _guard = state.begin_write()?;
    let queue = state.queue().clone();
    if queue.changes.is_empty() {
        return Ok(WriteReport::default());
    }
    let paths = state.paths.clone();
    let progress_app = app.clone();
    let out = state.io()?.call(move |ctx: &mut IoCtx| {
        let mut queue = queue;
        let Ok(session) = ctx.session() else {
            return Outcome {
                queue: None,
                result: Err(RcError::NotConnected),
                fresh: None,
            };
        };
        let mut backup = backup_fn(paths, backup);
        let result = session.write(&mut queue, &mut backup, &mut |done, total| {
            emit(&progress_app, BackendEvent::WriteProgress { done, total });
        });
        let fresh = session.read_snapshot().ok();
        Outcome {
            queue: Some(queue),
            result,
            fresh,
        }
    })?;
    match &out.result {
        Ok(r) => tracing::info!("wrote {} change(s)", r.written),
        Err(e) => tracing::warn!("write stopped: {e}"),
    }
    finish(&app, &state, out)
}

fn reset(app: AppHandle, state: &AppState, macros: bool) -> RcResult<WriteReport> {
    writable(state)?;
    let _guard = state.begin_write()?;
    let paths = state.paths.clone();
    let out = state.io()?.call(move |ctx: &mut IoCtx| {
        let Ok(session) = ctx.session() else {
            return Outcome {
                queue: None,
                result: Err(RcError::NotConnected),
                fresh: None,
            };
        };
        // Resets always take a backup (review change 9).
        let mut backup = backup_fn(paths, true);
        let result = if macros {
            session.reset_macros(&mut backup)
        } else {
            session.reset_keymap(&mut backup)
        };
        Outcome {
            queue: None,
            result,
            fresh: session.read_snapshot().ok(),
        }
    })?;
    finish(&app, state, out)
}

#[tauri::command]
pub async fn reset_keymap(app: AppHandle, state: State<'_, AppState>) -> RcResult<WriteReport> {
    reset(app, &state, false)
}

#[tauri::command]
pub async fn reset_macros(app: AppHandle, state: State<'_, AppState>) -> RcResult<WriteReport> {
    reset(app, &state, true)
}

#[tauri::command]
pub fn profiles_list(state: State<'_, AppState>) -> RcResult<Vec<ProfileMeta>> {
    let base = state.queue().base.clone();
    Ok(profiles::list(&state.paths, base.as_ref()))
}

/// Saves what the Keymap screen shows: the board plus pending edits.
#[tauri::command]
pub fn profile_save(state: State<'_, AppState>, name: String) -> RcResult<ProfileMeta> {
    let snap = {
        let q = state.queue();
        q.working().or_else(|| q.base.clone())
    }
    .ok_or(RcError::NotConnected)?;
    let mut meta = profiles::save(&state.paths, &name, &snap)?;
    let base = state.queue().base.clone();
    meta.live = base.is_some_and(|b| {
        profiles::load(&state.paths, &meta.name).is_ok_and(|p| profiles::matches(&p, &b))
    });
    Ok(meta)
}

/// Queues the edits that turn the board into the profile.
#[tauri::command]
pub fn profile_load(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
) -> RcResult<QueueView> {
    let p = profiles::load(&state.paths, &name)?;
    state.edit_queue(&app, |q| {
        if q.base.is_none() {
            return Err(RcError::NotConnected);
        }
        profiles::queue_profile(q, &p);
        Ok(())
    })
}

#[tauri::command]
pub fn profile_delete(state: State<'_, AppState>, name: String) -> RcResult<()> {
    profiles::delete(&state.paths, &name)
}

/// Typed paths without a drive letter start in the user's folder
/// (`%USERPROFILE%`), e.g. `Downloads\Work.rainy75.json`.
fn user_path(app: &AppHandle, path: &str) -> PathBuf {
    let p = PathBuf::from(path.trim());
    if p.is_absolute() {
        return p;
    }
    match app.path().home_dir() {
        Ok(home) => home.join(p),
        Err(_) => p,
    }
}

#[tauri::command]
pub fn profile_import(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
) -> RcResult<ProfileMeta> {
    profiles::import(&state.paths, &user_path(&app, &path))
}

#[tauri::command]
pub fn profile_export(
    app: AppHandle,
    state: State<'_, AppState>,
    name: String,
    path: String,
) -> RcResult<()> {
    profiles::export(&state.paths, &name, &user_path(&app, &path))
}

/// Show or hide the Fn overlay window.
#[tauri::command]
pub fn overlay_toggle(app: AppHandle) -> RcResult<()> {
    crate::overlay::toggle(&app);
    Ok(())
}

/// A fresh lighting read (four reads on channel 3), or the last one when
/// the board is busy or the read fails.
#[tauri::command]
pub async fn lighting(state: State<'_, AppState>) -> RcResult<LightingState> {
    if state.status().is_connected() && !state.is_writing() {
        if let Ok(Ok(l)) = state.io()?.call(|ctx: &mut IoCtx| {
            ctx.session()
                .and_then(|s| s.via.lighting().map_err(RcError::from))
        }) {
            return Ok(l);
        }
    }
    state
        .queue()
        .base
        .as_ref()
        .and_then(|b| b.lighting.clone())
        .ok_or(RcError::NotConnected)
}

#[tauri::command]
pub fn settings(state: State<'_, AppState>) -> RcResult<Settings> {
    Ok(state.settings())
}

#[tauri::command]
pub fn settings_set(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> RcResult<Settings> {
    let old = state.settings();
    state.set_settings(settings.clone())?;
    if old.overlay_shortcut != settings.overlay_shortcut {
        if let Err(e) =
            crate::overlay::register_shortcut(&app, settings.overlay_shortcut.as_deref())
        {
            // Keep the old shortcut working and tell the UI why.
            state.set_settings(Settings {
                overlay_shortcut: old.overlay_shortcut.clone(),
                ..settings
            })?;
            let _ = crate::overlay::register_shortcut(&app, old.overlay_shortcut.as_deref());
            return Err(e);
        }
    }
    Ok(state.settings())
}

#[tauri::command]
pub async fn save_diagnostics(
    state: State<'_, AppState>,
    include_macros: bool,
) -> RcResult<String> {
    let device = if state.is_writing() {
        DeviceInfo::default()
    } else {
        state
            .io()?
            .call(|ctx: &mut IoCtx| {
                let mut d = DeviceInfo {
                    product: ctx.candidate.as_ref().map(|c| c.product.clone()),
                    path: ctx.candidate.as_ref().map(|c| c.path.clone()),
                    ..Default::default()
                };
                if let Some(s) = ctx.session.as_ref() {
                    d.calibration_moved = s
                        .calibration_moves()
                        .into_iter()
                        .map(|(id, a, b)| (id.to_string(), a, b))
                        .collect();
                    d.calibration_unmatched = s
                        .calibration
                        .as_ref()
                        .map(|c| c.unmatched.iter().map(|s| s.to_string()).collect())
                        .unwrap_or_default();
                    d.macro_write_interrupted = s.macro_write_interrupted;
                    d.macro_decode_error = s.macro_decode_error.clone();
                }
                d
            })
            .unwrap_or_default()
    };
    let queue = state.queue().clone();
    diagnostics::save(
        &state.paths,
        &state.status(),
        &device,
        queue.base.clone(),
        &queue,
        &state.settings(),
        include_macros,
    )
}

/// Newest file in the Backups folder, by modified time.
fn latest_backup(state: &AppState) -> Option<PathBuf> {
    std::fs::read_dir(&state.paths.backups)
        .ok()?
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .ends_with(raincheck_core::profile::EXTENSION)
        })
        .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
        .map(|e| e.path())
}

/// Warnings for the app shell: interrupted macro write, re-applied edits.
#[tauri::command]
pub fn notices(state: State<'_, AppState>) -> RcResult<raincheck_core::Notices> {
    let macro_write_interrupted = state
        .io()
        .ok()
        .and_then(|io| {
            io.call(|ctx: &mut IoCtx| ctx.session.as_ref().map(|s| s.macro_write_interrupted))
                .ok()
                .flatten()
        })
        .unwrap_or(false);
    let reapplied = if state.queue().changes.is_empty() {
        0
    } else {
        *state.reapplied.lock().unwrap_or_else(|e| e.into_inner())
    };
    Ok(raincheck_core::Notices {
        macro_write_interrupted,
        reapplied,
        latest_backup: latest_backup(&state)
            .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())),
    })
}

/// Queue the newest backup, like loading a profile. The person still
/// reviews and writes it.
#[tauri::command]
pub fn restore_latest_backup(app: AppHandle, state: State<'_, AppState>) -> RcResult<QueueView> {
    let path = latest_backup(&state)
        .ok_or_else(|| RcError::Profile("There's no backup to restore yet.".into()))?;
    let p = profiles::read(&path)?;
    state.edit_queue(&app, |q| {
        if q.base.is_none() {
            return Err(RcError::NotConnected);
        }
        profiles::queue_profile(q, &p);
        Ok(())
    })
}

/// Hide the "edits were re-applied" notice.
#[tauri::command]
pub fn dismiss_reapplied(state: State<'_, AppState>) -> RcResult<()> {
    *state.reapplied.lock().unwrap_or_else(|e| e.into_inner()) = 0;
    Ok(())
}
