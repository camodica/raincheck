//! In-browser demo backend: no Windows, no keyboard.
//!
//! Workstream C owns this file. Target (spec review change 17): drive
//! `raincheck_proto::Session` over `MockKeyboard` so the demo runs the real
//! write flow. Until workstream B lands that flow, this is an in-memory
//! version over `ChangeQueue` that behaves the same way from the UI's side:
//! writes apply the queue to the "board", emit progress, snapshot and queue
//! events, and take a backup profile first. Starts from the design's sample
//! state (Caps Lock -> Esc pending, "Everyday" live).

use raincheck_core::{
    layout,
    profile::{Profile, ProfileMeta, FORMAT},
    BackendEvent, ChangeQueue, ConnectionStatus, DeviceFingerprint, Keycode, Keymap, LightingState,
    Macro, MacroStep, PendingChange, QueueView, RcError, RcResult, Settings, Snapshot, WriteReport,
};
use std::sync::{Arc, Mutex};

type Listener = Arc<dyn Fn(BackendEvent) + Send + Sync>;

struct DemoState {
    status: ConnectionStatus,
    /// What is "on the keyboard".
    board: Snapshot,
    queue: ChangeQueue,
    settings: Settings,
    profiles: Vec<Profile>,
    /// Name of the profile the board currently matches, if any.
    live: Option<String>,
    listeners: Vec<Listener>,
}

#[derive(Clone)]
pub struct DemoBackend(Arc<Mutex<DemoState>>);

fn now_iso() -> String {
    js_sys::Date::new_0().to_iso_string().into()
}

fn today() -> String {
    now_iso().chars().take(10).collect()
}

/// Factory layer contents: layer 1 (Fn) is transparent in the demo, the
/// rest copy the base layer.
fn factory_keymap() -> Keymap {
    let mut keymap = Keymap::default();
    let l0 = layout::default_layer0();
    for (l, layer) in keymap.layers.iter_mut().enumerate() {
        *layer = if l == 1 {
            vec![Keycode::TRANSPARENT; raincheck_core::SLOTS]
        } else {
            l0.clone()
        };
    }
    keymap
}

fn sample_macros() -> Vec<Macro> {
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
    macros
}

fn sample_snapshot() -> Snapshot {
    Snapshot {
        fingerprint: DeviceFingerprint::expected_wired(),
        keymap: factory_keymap(),
        macros: sample_macros(),
        lighting: Some(LightingState {
            brightness: 128,
            effect: 7,
            speed: 2,
            hue: 142,
            saturation: 188,
        }),
    }
}

fn profile(name: &str, saved: &str, keymap: Keymap, macros: Vec<Macro>) -> Profile {
    Profile {
        format: FORMAT,
        name: name.into(),
        device: DeviceFingerprint::expected_wired(),
        saved: saved.into(),
        keymap,
        macros,
    }
}

/// Apply every pending change to a snapshot (doesn't rely on
/// `ChangeQueue::working`, so the demo works before workstream A lands).
fn apply(base: &Snapshot, changes: &[raincheck_core::QueuedChange]) -> Snapshot {
    let mut s = base.clone();
    for c in changes {
        apply_one(&mut s, &c.change);
    }
    s
}

fn apply_one(s: &mut Snapshot, c: &PendingChange) {
    match c {
        PendingChange::SetKey {
            layer, key_id, to, ..
        } => {
            if let Some(k) = layout::key(key_id) {
                s.keymap.set(*layer as usize, k.slot(), *to);
            }
        }
        PendingChange::SetMacros { to, .. } => s.macros = to.clone(),
    }
}

impl Default for DemoBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoBackend {
    pub fn new() -> Self {
        let snap = sample_snapshot();
        let mut queue = ChangeQueue::new(snap.clone());
        queue.set_key(0, "Caps", Keycode(0x0029));
        let mut gaming = snap.keymap.clone();
        if let Some(k) = layout::key("Win") {
            gaming.set(0, k.slot(), Keycode::NO);
        }
        let profiles = vec![
            profile(
                "Everyday",
                "2026-12-01T18:00:00Z",
                snap.keymap.clone(),
                snap.macros.clone(),
            ),
            profile("Wobkey default", "", factory_keymap(), vec![]),
            profile(
                "Gaming",
                "2026-11-28T20:00:00Z",
                gaming,
                sample_macros().into_iter().take(1).collect(),
            ),
        ];
        Self(Arc::new(Mutex::new(DemoState {
            status: ConnectionStatus::Wired(snap.fingerprint.clone()),
            board: snap,
            queue,
            settings: Settings::default(),
            profiles,
            live: Some("Everyday".into()),
            listeners: Vec::new(),
        })))
    }

    fn with<R>(&self, f: impl FnOnce(&mut DemoState) -> R) -> R {
        let mut g = self.0.lock().expect("demo state");
        f(&mut g)
    }

    /// Send events outside the lock so listeners may call back in.
    fn emit(&self, events: Vec<BackendEvent>) {
        let ls: Vec<Listener> = self.with(|s| s.listeners.clone());
        for ev in events {
            for l in &ls {
                l(ev.clone());
            }
        }
    }

    fn view(s: &DemoState) -> QueueView {
        QueueView {
            changes: s.queue.changes.clone(),
        }
    }

    fn connected(s: &DemoState) -> RcResult<()> {
        if s.status.is_connected() {
            Ok(())
        } else {
            Err(RcError::NotConnected)
        }
    }

    fn writable(s: &DemoState) -> RcResult<()> {
        Self::connected(s)?;
        if s.settings.safe_mode || !s.status.can_write() {
            return Err(RcError::ReadOnly);
        }
        Ok(())
    }

    fn save_profile(s: &mut DemoState, name: &str, snap: &Snapshot) -> ProfileMeta {
        let p = profile(name, &now_iso(), snap.keymap.clone(), snap.macros.clone());
        s.profiles.retain(|x| x.name != name);
        s.profiles.push(p);
        Self::meta(s, s.profiles.last().expect("just pushed"))
    }

    fn meta(s: &DemoState, p: &Profile) -> ProfileMeta {
        ProfileMeta {
            name: p.name.clone(),
            saved: p.saved.clone(),
            macro_count: p.macros.iter().filter(|m| !m.steps.is_empty()).count(),
            builtin: p.name == "Wobkey default",
            live: s.live.as_deref() == Some(p.name.as_str()),
        }
    }

    pub fn subscribe(&self, f: Box<dyn Fn(BackendEvent) + Send + Sync>) {
        self.with(|s| s.listeners.push(Arc::from(f)));
    }

    pub fn status(&self) -> RcResult<ConnectionStatus> {
        Ok(self.with(|s| s.status.clone()))
    }

    pub fn snapshot(&self) -> RcResult<Snapshot> {
        Ok(self.with(|s| s.board.clone()))
    }

    pub fn queue(&self) -> RcResult<QueueView> {
        Ok(self.with(|s| Self::view(s)))
    }

    pub fn queue_set_key(&self, layer: u8, key_id: &str, code: Keycode) -> RcResult<QueueView> {
        if code.is_dangerous() {
            return Err(RcError::Profile(
                "That key could brick or wipe the keyboard, so Raincheck won't set it.".into(),
            ));
        }
        if layout::key(key_id).is_none() || layer as usize >= raincheck_core::LAYERS {
            return Err(RcError::Io(format!(
                "Unknown key {key_id} on layer {layer}"
            )));
        }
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

    /// The spec's write flow, in memory: check the base still matches the
    /// board, back up first (abort if that fails), land each change in
    /// order with progress, then report.
    pub fn write(&self, backup: bool) -> RcResult<WriteReport> {
        let mut events = Vec::new();
        let res = self.with(|s| -> RcResult<WriteReport> {
            Self::writable(s)?;
            if s.queue.base.as_ref() != Some(&s.board) {
                return Err(RcError::Conflict);
            }
            let backup_path = if backup {
                let name = format!("Backup {}", today());
                let board = s.board.clone();
                Self::save_profile(s, &name, &board);
                Some(format!("Documents\\Raincheck\\{name}.rainy75.json"))
            } else {
                None
            };
            let changes = s.queue.changes.clone();
            let total = changes.len();
            for (i, c) in changes.iter().enumerate() {
                apply_one(&mut s.board, &c.change);
                s.queue.changes.retain(|x| x.id != c.id);
                events.push(BackendEvent::WriteProgress { done: i + 1, total });
            }
            // Every change landed: the board is the new base.
            let next = s.queue.next_id;
            s.queue = ChangeQueue::new(s.board.clone());
            s.queue.next_id = next.max(1);
            if total > 0 {
                s.live = None;
            }
            events.push(BackendEvent::Snapshot(Box::new(s.board.clone())));
            events.push(BackendEvent::Queue(Self::view(s)));
            Ok(WriteReport {
                written: total,
                failed: vec![],
                backup: backup_path,
            })
        });
        self.emit(events);
        res
    }

    fn reset(&self, macros: bool) -> RcResult<WriteReport> {
        let mut events = Vec::new();
        let res = self.with(|s| -> RcResult<WriteReport> {
            Self::writable(s)?;
            let board = s.board.clone();
            Self::save_profile(s, "Before reset", &board);
            if macros {
                s.board.macros = vec![Macro::default(); raincheck_core::MACRO_COUNT];
            } else {
                s.board.keymap = factory_keymap();
                s.live = Some("Wobkey default".into());
            }
            // Keep pending edits, rebased on the new board.
            let pending = s.queue.changes.clone();
            let next = s.queue.next_id;
            s.queue = ChangeQueue::new(s.board.clone());
            s.queue.next_id = next.max(1);
            for c in pending {
                match c.change {
                    PendingChange::SetKey {
                        layer, key_id, to, ..
                    } => s.queue.set_key(layer, &key_id, to),
                    PendingChange::SetMacros { to, .. } => s.queue.set_macros(to),
                }
            }
            events.push(BackendEvent::Snapshot(Box::new(s.board.clone())));
            events.push(BackendEvent::Queue(Self::view(s)));
            Ok(WriteReport {
                written: 1,
                failed: vec![],
                backup: Some("Documents\\Raincheck\\Before reset.rainy75.json".into()),
            })
        });
        self.emit(events);
        res
    }

    pub fn reset_keymap(&self) -> RcResult<WriteReport> {
        self.reset(false)
    }

    pub fn reset_macros(&self) -> RcResult<WriteReport> {
        self.reset(true)
    }

    pub fn profiles_list(&self) -> RcResult<Vec<ProfileMeta>> {
        Ok(self.with(|s| s.profiles.iter().map(|p| Self::meta(s, p)).collect()))
    }

    pub fn profile_save(&self, name: &str) -> RcResult<ProfileMeta> {
        let name = name.trim();
        if name.is_empty() {
            return Err(RcError::Profile("Give the profile a name.".into()));
        }
        if name == "Wobkey default" {
            return Err(RcError::Profile(
                "“Wobkey default” is built in. Pick another name.".into(),
            ));
        }
        self.with(|s| {
            Self::connected(s)?;
            let working = apply(&s.board, &s.queue.changes);
            let m = Self::save_profile(s, name, &working);
            if s.queue.changes.is_empty() {
                s.live = Some(name.to_string());
            }
            Ok(ProfileMeta {
                live: s.live.as_deref() == Some(name),
                ..m
            })
        })
    }

    /// Queue whatever it takes to turn the current setup into the profile.
    pub fn profile_load(&self, name: &str) -> RcResult<QueueView> {
        let res = self.with(|s| -> RcResult<QueueView> {
            Self::connected(s)?;
            let p = s
                .profiles
                .iter()
                .find(|p| p.name == name)
                .cloned()
                .ok_or_else(|| RcError::Profile(format!("There's no profile called {name}.")))?;
            let working = apply(&s.board, &s.queue.changes);
            for l in 0..raincheck_core::LAYERS {
                for k in layout::KEYS.iter() {
                    let want = p.keymap.get(l, k.slot());
                    if working.keymap.get(l, k.slot()) != want && !want.is_dangerous() {
                        s.queue.set_key(l as u8, k.id, want);
                    }
                }
            }
            if !p.macros.is_empty() && p.macros != working.macros {
                let mut m = p.macros.clone();
                m.resize(raincheck_core::MACRO_COUNT, Macro::default());
                s.queue.set_macros(m);
            }
            Ok(Self::view(s))
        });
        if let Ok(q) = &res {
            self.emit(vec![BackendEvent::Queue(q.clone())]);
        }
        res
    }

    pub fn profile_delete(&self, name: &str) -> RcResult<()> {
        self.with(|s| {
            if name == "Wobkey default" {
                return Err(RcError::Profile(
                    "The Wobkey default can't be deleted.".into(),
                ));
            }
            s.profiles.retain(|p| p.name != name);
            if s.live.as_deref() == Some(name) {
                s.live = None;
            }
            Ok(())
        })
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
            Self::connected(s)?;
            s.board.lighting.clone().ok_or(RcError::NotConnected)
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
        self.emit(vec![BackendEvent::Connection(ev)]);
    }
}
