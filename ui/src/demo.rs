//! In-browser demo backend: no Windows, no keyboard.
//!
//! Workstream C owns this file. Per spec review change 17 the demo drives
//! the real `raincheck_proto::Session` over `MockKeyboard`, so demo writes
//! run the same flow as the app: conflict check against a fresh read,
//! backup first, per-key write + readback, landing each verified change.
//! Starts from the design's sample state (Caps Lock -> Esc pending,
//! "Everyday" live).
//!
//! Hidden switches for trying failure paths (append to the URL):
//! `?demo&fault=verify` (key writes don't stick), `?demo&fault=unplug`
//! (cable pulled part-way through a write), `?demo&fault=timeout`.

use raincheck_core::{
    layout, macros,
    profile::{Profile, ProfileMeta, FORMAT},
    BackendEvent, ChangeQueue, ConnectionStatus, DeviceFingerprint, Keycode, Keymap, LightingState,
    Macro, MacroStep, PendingChange, QueueView, RcError, RcResult, Settings, Snapshot, WriteReport,
};
use raincheck_proto::{MockKeyboard, Session};
use std::sync::{Arc, Mutex};

type Listener = Arc<dyn Fn(BackendEvent) + Send + Sync>;

struct DemoState {
    status: ConnectionStatus,
    session: Session<MockKeyboard>,
    /// Last read of the board (macro names filled in from `names`).
    board: Snapshot,
    /// The board doesn't store macro names; the app keeps them.
    names: Vec<String>,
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

fn url_search() -> String {
    web_sys::window()
        .and_then(|w| w.location().search().ok())
        .unwrap_or_default()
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

/// Apply every pending change to a snapshot.
fn apply(base: &Snapshot, changes: &[raincheck_core::QueuedChange]) -> Snapshot {
    let mut s = base.clone();
    for c in changes {
        match &c.change {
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
    s
}

fn name_macros(snap: &mut Snapshot, names: &[String]) {
    for (m, n) in snap.macros.iter_mut().zip(names) {
        if !m.steps.is_empty() && m.name.is_empty() {
            m.name = n.clone();
        }
    }
}

/// Save (or replace) a profile in the list.
fn save_into(profiles: &mut Vec<Profile>, name: &str, snap: &Snapshot) {
    let p = profile(name, &now_iso(), snap.keymap.clone(), snap.macros.clone());
    profiles.retain(|x| x.name != name);
    profiles.push(p);
}

impl Default for DemoBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl DemoBackend {
    pub fn new() -> Self {
        let mut mock = MockKeyboard::default();
        let sample = sample_macros();
        if let Ok(mut bytes) = macros::encode(&sample) {
            bytes.resize(mock.macro_buf.len(), 0);
            mock.macro_buf = bytes;
        }
        let factory = mock.factory.clone();
        let fp = mock.usb_fingerprint();
        let mut session = Session::open(mock, fp).expect("mock handshake");
        let mut board = session.read_snapshot().expect("mock read");
        let names: Vec<String> = sample.iter().map(|m| m.name.clone()).collect();
        name_macros(&mut board, &names);

        let search = url_search();
        let faults = &mut session.via.t.faults;
        if search.contains("fault=verify") {
            faults.ignore_key_writes = true;
        }
        if search.contains("fault=unplug") {
            // The write first re-reads the board (about 60 requests), then
            // writes and reads back each key: this pulls the cable after
            // the first key lands.
            faults.disconnect_after = Some(62);
        }
        if search.contains("fault=timeout") {
            faults.drop_replies = 6;
        }

        let mut queue = ChangeQueue::new(board.clone());
        queue.set_key(0, "Caps", Keycode(0x0029));

        let mut gaming = board.keymap.clone();
        if let Some(k) = layout::key("Win") {
            gaming.set(0, k.slot(), Keycode::NO);
        }
        let profiles = vec![
            profile(
                "Everyday",
                "2026-12-01T18:00:00Z",
                board.keymap.clone(),
                board.macros.clone(),
            ),
            profile("Wobkey default", "", factory, vec![]),
            profile(
                "Gaming",
                "2026-11-28T20:00:00Z",
                gaming,
                sample.into_iter().take(1).collect(),
            ),
        ];
        Self(Arc::new(Mutex::new(DemoState {
            status: ConnectionStatus::Wired(board.fingerprint.clone()),
            session,
            board,
            names,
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

    /// Re-read the board after a write or reset. The queue's base becomes
    /// the fresh read; pending edits keep their target values.
    fn reread(s: &mut DemoState, events: &mut Vec<BackendEvent>) {
        match s.session.read_snapshot() {
            Ok(mut snap) => {
                name_macros(&mut snap, &s.names);
                s.board = snap;
            }
            Err(RcError::NotConnected) | Err(RcError::Timeout) | Err(RcError::Io(_)) => {
                if !s.session.via.t.connected {
                    s.status = ConnectionStatus::Disconnected;
                    events.push(BackendEvent::Connection(s.status.clone()));
                }
                return;
            }
            Err(_) => return,
        }
        let pending = std::mem::take(&mut s.queue.changes);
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

    /// The real write flow (`Session::write`) against the mock keyboard.
    pub fn write(&self, backup: bool) -> RcResult<WriteReport> {
        let mut events = Vec::new();
        let res = self.with(|s| -> RcResult<WriteReport> {
            Self::writable(s)?;
            // Macro names to keep if the macro change lands.
            let macro_target = s.queue.changes.iter().rev().find_map(|c| match &c.change {
                PendingChange::SetMacros { to, .. } => Some((c.id, to.clone())),
                _ => None,
            });
            let total = s.queue.changes.len();
            let DemoState {
                session,
                queue,
                profiles,
                ..
            } = s;
            let mut backup_fn = |fresh: &Snapshot| -> Result<Option<String>, String> {
                if !backup {
                    return Ok(None);
                }
                let name = format!("Backup {}", today());
                save_into(profiles, &name, fresh);
                Ok(Some(format!("Documents\\Raincheck\\{name}.rainy75.json")))
            };
            let mut progress = |done: usize, total: usize| {
                events.push(BackendEvent::WriteProgress { done, total });
            };
            let res = session.write(queue, &mut backup_fn, &mut progress);
            if let Some((id, to)) = macro_target {
                if !s.queue.changes.iter().any(|c| c.id == id) {
                    s.names = to.iter().map(|m| m.name.clone()).collect();
                }
            }
            if s.queue.changes.len() < total {
                s.live = None;
            }
            Self::reread(s, &mut events);
            res
        });
        self.emit(events);
        res
    }

    fn reset(&self, macros: bool) -> RcResult<WriteReport> {
        let mut events = Vec::new();
        let res = self.with(|s| -> RcResult<WriteReport> {
            Self::writable(s)?;
            let DemoState {
                session, profiles, ..
            } = s;
            let mut backup_fn = |fresh: &Snapshot| -> Result<Option<String>, String> {
                save_into(profiles, "Before reset", fresh);
                Ok(Some(
                    "Documents\\Raincheck\\Before reset.rainy75.json".into(),
                ))
            };
            let res = if macros {
                session.reset_macros(&mut backup_fn)
            } else {
                session.reset_keymap(&mut backup_fn)
            };
            if res.is_ok() {
                if macros {
                    s.names.clear();
                } else {
                    s.live = Some("Wobkey default".into());
                }
            }
            Self::reread(s, &mut events);
            res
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
            save_into(&mut s.profiles, name, &working);
            let m = Self::meta(s, s.profiles.last().expect("just saved"));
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
        let mut events = Vec::new();
        self.with(|s| {
            s.session.via.t.connected = connected;
            s.session.via.t.faults.disconnect_after = None;
            s.status = if connected {
                ConnectionStatus::Wired(s.session.fingerprint.clone())
            } else {
                ConnectionStatus::Disconnected
            };
            events.push(BackendEvent::Connection(s.status.clone()));
            if connected {
                Self::reread(s, &mut events);
            }
        });
        self.emit(events);
    }
}
