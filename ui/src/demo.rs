//! In-browser demo backend: no Windows, no keyboard.
//!
//! Workstream C owns this file. Target (spec review change 17): drive
//! `raincheck_proto::Session` over `MockKeyboard` so the demo runs the real
//! write flow. SCAFFOLD: a plain in-memory version over `ChangeQueue` with
//! the design's sample state (Caps Lock -> Esc pending, "Everyday" live).

use raincheck_core::{
    layout, profile::ProfileMeta, BackendEvent, ChangeQueue, ConnectionStatus, DeviceFingerprint,
    Keycode, Keymap, LightingState, Macro, MacroStep, QueueView, RcError, RcResult, Settings,
    Snapshot, WriteReport,
};
use std::sync::{Arc, Mutex};

type Listener = Box<dyn Fn(BackendEvent) + Send + Sync>;

struct DemoState {
    status: ConnectionStatus,
    queue: ChangeQueue,
    settings: Settings,
    listeners: Vec<Listener>,
}

#[derive(Clone)]
pub struct DemoBackend(Arc<Mutex<DemoState>>);

fn sample_snapshot() -> Snapshot {
    let mut keymap = Keymap::default();
    let l0 = layout::default_layer0();
    for (l, layer) in keymap.layers.iter_mut().enumerate() {
        *layer = if l == 1 {
            vec![Keycode::TRANSPARENT; raincheck_core::SLOTS]
        } else {
            l0.clone()
        };
    }
    let mut macros = vec![Macro::default(); raincheck_core::MACRO_COUNT];
    macros[0] = Macro {
        name: "Task Manager".into(),
        steps: vec![
            MacroStep::Down(0xE0),
            MacroStep::Down(0xE1),
            MacroStep::Tap(0x29),
            MacroStep::Up(0xE1),
            MacroStep::Up(0xE0),
        ],
    };
    macros[1] = Macro {
        name: "Snip a screenshot".into(),
        steps: vec![
            MacroStep::Down(0xE3),
            MacroStep::Down(0xE1),
            MacroStep::Tap(0x16),
            MacroStep::Up(0xE1),
            MacroStep::Up(0xE3),
        ],
    };
    Snapshot {
        fingerprint: DeviceFingerprint::expected_wired(),
        keymap,
        macros,
        lighting: Some(LightingState {
            brightness: 128,
            effect: 7,
            speed: 2,
            hue: 142,
            saturation: 188,
        }),
    }
}

impl DemoBackend {
    pub fn new() -> Self {
        let snap = sample_snapshot();
        let mut queue = ChangeQueue::new(snap.clone());
        queue.set_key(0, "Caps", Keycode(0x0029));
        Self(Arc::new(Mutex::new(DemoState {
            status: ConnectionStatus::Wired(snap.fingerprint.clone()),
            queue,
            settings: Settings::default(),
            listeners: Vec::new(),
        })))
    }

    fn with<R>(&self, f: impl FnOnce(&mut DemoState) -> R) -> R {
        let mut g = self.0.lock().expect("demo state");
        f(&mut g)
    }

    fn view(s: &DemoState) -> QueueView {
        QueueView {
            changes: s.queue.changes.clone(),
        }
    }

    pub fn subscribe(&self, f: Listener) {
        self.with(|s| s.listeners.push(f));
    }

    pub fn status(&self) -> RcResult<ConnectionStatus> {
        Ok(self.with(|s| s.status.clone()))
    }

    pub fn snapshot(&self) -> RcResult<Snapshot> {
        self.with(|s| s.queue.base.clone().ok_or(RcError::NotConnected))
    }

    pub fn queue(&self) -> RcResult<QueueView> {
        Ok(self.with(|s| Self::view(s)))
    }

    pub fn queue_set_key(&self, layer: u8, key_id: &str, code: Keycode) -> RcResult<QueueView> {
        Ok(self.with(|s| {
            s.queue.set_key(layer, key_id, code);
            Self::view(s)
        }))
    }

    pub fn queue_set_macros(&self, macros: Vec<Macro>) -> RcResult<QueueView> {
        Ok(self.with(|s| {
            s.queue.set_macros(macros);
            Self::view(s)
        }))
    }

    pub fn queue_undo(&self, id: u64) -> RcResult<QueueView> {
        Ok(self.with(|s| {
            s.queue.undo(id);
            Self::view(s)
        }))
    }

    pub fn queue_discard(&self) -> RcResult<QueueView> {
        Ok(self.with(|s| {
            s.queue.discard();
            Self::view(s)
        }))
    }

    pub fn write(&self, backup: bool) -> RcResult<WriteReport> {
        self.with(|s| {
            if s.settings.safe_mode {
                return Err(RcError::ReadOnly);
            }
            let working = s.queue.working();
            let n = s.queue.changes.len();
            s.queue = ChangeQueue::new(working.ok_or(RcError::NotConnected)?);
            Ok(WriteReport {
                written: n,
                failed: vec![],
                backup: backup.then(|| "Documents\\Raincheck\\Backup (demo).rainy75.json".into()),
            })
        })
    }

    pub fn reset_keymap(&self) -> RcResult<WriteReport> {
        Ok(WriteReport::default())
    }

    pub fn reset_macros(&self) -> RcResult<WriteReport> {
        Ok(WriteReport::default())
    }

    pub fn profiles_list(&self) -> RcResult<Vec<ProfileMeta>> {
        let p = |name: &str, saved: &str, macro_count, builtin, live| ProfileMeta {
            name: name.into(),
            saved: saved.into(),
            macro_count,
            builtin,
            live,
        };
        Ok(vec![
            p("Everyday", "2026-12-01T18:00:00Z", 2, false, true),
            p("Wobkey default", "", 0, true, false),
            p("Gaming", "2026-11-28T20:00:00Z", 1, false, false),
        ])
    }

    pub fn profile_save(&self, name: &str) -> RcResult<ProfileMeta> {
        Ok(ProfileMeta {
            name: name.into(),
            saved: "2026-12-02T09:00:00Z".into(),
            macro_count: 2,
            builtin: false,
            live: true,
        })
    }

    pub fn profile_load(&self, _name: &str) -> RcResult<QueueView> {
        self.queue()
    }

    pub fn profile_delete(&self, _name: &str) -> RcResult<()> {
        Ok(())
    }

    pub fn profile_import(&self, path: &str) -> RcResult<ProfileMeta> {
        Err(RcError::Profile(format!(
            "Import isn't available in the demo ({path})."
        )))
    }

    pub fn profile_export(&self, _name: &str, _path: &str) -> RcResult<()> {
        Ok(())
    }

    pub fn lighting(&self) -> RcResult<LightingState> {
        self.with(|s| {
            s.queue
                .base
                .as_ref()
                .and_then(|b| b.lighting.clone())
                .ok_or(RcError::NotConnected)
        })
    }

    pub fn settings(&self) -> RcResult<Settings> {
        Ok(self.with(|s| s.settings.clone()))
    }

    pub fn settings_set(&self, settings: Settings) -> RcResult<Settings> {
        Ok(self.with(|s| {
            s.settings = settings.clone();
            settings
        }))
    }

    pub fn save_diagnostics(&self, _include_macros: bool) -> RcResult<String> {
        Ok("Documents\\Raincheck\\diagnostics (demo).zip".into())
    }

    /// Demo-only: simulate unplugging / replugging the cable.
    #[allow(dead_code)]
    pub fn set_connected(&self, connected: bool) {
        let ev = self.with(|s| {
            s.status = if connected {
                ConnectionStatus::Wired(DeviceFingerprint::expected_wired())
            } else {
                ConnectionStatus::Disconnected
            };
            s.status.clone()
        });
        self.with(|s| {
            s.listeners
                .iter()
                .for_each(|l| l(BackendEvent::Connection(ev.clone())))
        });
    }
}
