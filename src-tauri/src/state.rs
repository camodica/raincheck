use crate::logging::Logging;
use crate::store::{self, Paths};
use raincheck_core::{
    BackendEvent, ChangeQueue, ConnectionStatus, Macro, PendingChange, QueueView, RcError,
    RcResult, Settings, Snapshot, EVENT_NAME,
};
use raincheck_device::IoThread;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use tauri::{AppHandle, Emitter};

/// Backend state shared by commands.
///
/// Lock rule: never hold `queue`, `status` or `settings` across an
/// `io.call(...)`, because the I/O thread takes those locks when it
/// reports a connect.
pub struct AppState {
    pub status: Mutex<ConnectionStatus>,
    pub queue: Mutex<ChangeQueue>,
    pub settings: Mutex<Settings>,
    pub paths: Paths,
    pub io: OnceLock<IoThread>,
    pub logging: Logging,
    /// Queued edits re-applied onto a changed board (see `adopt_snapshot`).
    pub reapplied: Mutex<usize>,
    writing: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while holding a lock must not brick the app.
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Held while a write or reset runs; queue edits return `Busy`.
pub struct WriteGuard<'a>(&'a AtomicBool);

impl Drop for WriteGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl AppState {
    pub fn new(paths: Paths, logging: Logging) -> Self {
        let queue = store::load_queue(&paths);
        let settings = store::load_settings(&paths);
        Self {
            status: Mutex::new(ConnectionStatus::Disconnected),
            queue: Mutex::new(queue),
            settings: Mutex::new(settings),
            paths,
            io: OnceLock::new(),
            logging,
            reapplied: Mutex::new(0),
            writing: AtomicBool::new(false),
        }
    }

    pub fn io(&self) -> RcResult<&IoThread> {
        self.io
            .get()
            .ok_or_else(|| RcError::Io("the device thread isn't running".into()))
    }

    pub fn status(&self) -> ConnectionStatus {
        lock(&self.status).clone()
    }

    pub fn set_status(&self, s: ConnectionStatus) {
        *lock(&self.status) = s;
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    pub fn set_settings(&self, s: Settings) -> RcResult<()> {
        store::save_json(&self.paths.settings(), &s)?;
        self.logging.set_trace(s.trace_logging);
        *lock(&self.settings) = s;
        Ok(())
    }

    pub fn queue(&self) -> MutexGuard<'_, ChangeQueue> {
        lock(&self.queue)
    }

    pub fn view(&self) -> QueueView {
        QueueView {
            changes: self.queue().changes.clone(),
        }
    }

    pub fn is_writing(&self) -> bool {
        self.writing.load(Ordering::SeqCst)
    }

    pub fn begin_write(&self) -> RcResult<WriteGuard<'_>> {
        if self.writing.swap(true, Ordering::SeqCst) {
            return Err(RcError::Busy);
        }
        Ok(WriteGuard(&self.writing))
    }

    /// Run a queue edit, persist, and tell the UI.
    pub fn edit_queue(
        &self,
        app: &AppHandle,
        f: impl FnOnce(&mut ChangeQueue) -> RcResult<()>,
    ) -> RcResult<QueueView> {
        if self.is_writing() {
            return Err(RcError::Busy);
        }
        let view = {
            let mut q = self.queue();
            f(&mut q)?;
            store::save_queue(&self.paths, &q);
            QueueView {
                changes: q.changes.clone(),
            }
        };
        emit(app, BackendEvent::Queue(view.clone()));
        Ok(view)
    }

    /// A fresh read from the board becomes the base. If the saved queue was
    /// built on a different base, its edits are re-applied on top of the new
    /// one: edits that now match the board disappear, the rest stay queued
    /// with corrected `from` values.
    pub fn adopt_snapshot(&self, app: &AppHandle, snap: Snapshot) {
        let view = {
            let mut q = self.queue();
            let same = q
                .base
                .as_ref()
                .is_some_and(|b| b.keymap == snap.keymap && same_macros(&b.macros, &snap.macros));
            if same || q.changes.is_empty() {
                q.base = Some(snap.clone());
            } else {
                tracing::warn!(
                    "the board changed since {} queued edit(s) were made; re-applying them",
                    q.changes.len()
                );
                let old = std::mem::take(&mut q.changes);
                *lock(&self.reapplied) = old.len();
                q.base = Some(snap.clone());
                for c in old {
                    match c.change {
                        PendingChange::SetKey {
                            layer, key_id, to, ..
                        } => q.set_key(layer, &key_id, to),
                        PendingChange::SetMacros { to, .. } => q.set_macros(to),
                    }
                }
            }
            if q.next_id == 0 {
                q.next_id = 1;
            }
            store::save_queue(&self.paths, &q);
            QueueView {
                changes: q.changes.clone(),
            }
        };
        emit(app, BackendEvent::Snapshot(Box::new(snap)));
        emit(app, BackendEvent::Queue(view));
    }
}

fn same_macros(a: &[Macro], b: &[Macro]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.steps == y.steps)
}

pub fn emit(app: &AppHandle, ev: BackendEvent) {
    if let Err(e) = app.emit(EVENT_NAME, ev) {
        tracing::warn!("couldn't emit event: {e}");
    }
}
