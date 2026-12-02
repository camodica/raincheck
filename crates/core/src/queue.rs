//! The queue of changes waiting to be written. Workstream A owns this file.
//!
//! Rules (spec "Change queue and safe writes" + review change 8):
//! - editing the same key twice collapses into one change;
//! - setting a key back to its base value removes the change;
//! - `land(id)` is called by the write flow as each change verifies: it
//!   removes the change AND advances the base snapshot, so a partial write
//!   never looks like a conflict.
//!
//! The spec's `LoadProfile {name}` is not a queue entry: `load_profile`
//! expands a profile into ordinary key and macro changes.

use crate::api::{QueueView, Snapshot};
use crate::keycode::Keycode;
use crate::macros::Macro;
use crate::profile::Profile;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PendingChange {
    SetKey {
        layer: u8,
        key_id: String,
        from: Keycode,
        to: Keycode,
    },
    SetMacros {
        from: Vec<Macro>,
        to: Vec<Macro>,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct QueuedChange {
    pub id: u64,
    pub change: PendingChange,
}

/// Base snapshot + pending changes. This whole struct is what gets saved to
/// `%APPDATA%\Raincheck\pending.json` (atomically: temp file + rename).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ChangeQueue {
    pub base: Option<Snapshot>,
    pub changes: Vec<QueuedChange>,
    pub next_id: u64,
}

/// Macros padded to the board's 16 slots, so `[]` and 16 empty macros
/// compare equal.
fn padded(macros: &[Macro]) -> Vec<Macro> {
    let mut v = macros.to_vec();
    if v.len() < crate::MACRO_COUNT {
        v.resize(crate::MACRO_COUNT, Macro::default());
    }
    v
}

fn slot_of(key_id: &str) -> Option<usize> {
    crate::layout::key(key_id).map(|k| k.slot())
}

impl ChangeQueue {
    pub fn new(base: Snapshot) -> Self {
        Self {
            base: Some(base),
            changes: Vec::new(),
            next_id: 1,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    pub fn len(&self) -> usize {
        self.changes.len()
    }

    /// What the UI's "Changes to write" list shows.
    pub fn view(&self) -> QueueView {
        QueueView {
            changes: self.changes.clone(),
        }
    }

    fn base_key(&self, layer: u8, key_id: &str) -> Keycode {
        self.base
            .as_ref()
            .and_then(|b| b.keymap.layers.get(layer as usize))
            .and_then(|l| slot_of(key_id).and_then(|s| l.get(s).copied()))
            .unwrap_or(Keycode::NO)
    }

    fn base_macros(&self) -> Vec<Macro> {
        padded(
            &self
                .base
                .as_ref()
                .map(|b| b.macros.clone())
                .unwrap_or_default(),
        )
    }

    /// Queue a key change. A second edit to the same key replaces the
    /// first (keeping its id and place in the list); setting the key back
    /// to its base value removes the change. Unknown key ids and layers
    /// are ignored.
    pub fn set_key(&mut self, layer: u8, key_id: &str, to: Keycode) {
        if slot_of(key_id).is_none() || layer as usize >= crate::LAYERS {
            return;
        }
        let from = self.base_key(layer, key_id);
        let existing = self.changes.iter().position(|c| {
            matches!(&c.change, PendingChange::SetKey { layer: l, key_id: k, .. }
                if *l == layer && k == key_id)
        });
        match existing {
            Some(i) if to == from => {
                self.changes.remove(i);
            }
            Some(i) => {
                if let PendingChange::SetKey { to: t, .. } = &mut self.changes[i].change {
                    *t = to;
                }
            }
            None if to == from => {}
            None => self.push(PendingChange::SetKey {
                layer,
                key_id: key_id.to_string(),
                from,
                to,
            }),
        }
    }

    /// Queue a replacement of all macros, collapsing and cancelling like
    /// `set_key`. Lists shorter than 16 are padded with empty macros.
    pub fn set_macros(&mut self, to: Vec<Macro>) {
        let to = padded(&to);
        let from = self.base_macros();
        let existing = self
            .changes
            .iter()
            .position(|c| matches!(c.change, PendingChange::SetMacros { .. }));
        match existing {
            Some(i) if to == from => {
                self.changes.remove(i);
            }
            Some(i) => {
                if let PendingChange::SetMacros { to: t, .. } = &mut self.changes[i].change {
                    *t = to;
                }
            }
            None if to == from => {}
            None => self.push(PendingChange::SetMacros { from, to }),
        }
    }

    /// Queue everything needed to make the board match a profile: one
    /// key change per physical key and layer that differs, plus macros.
    /// Slots that aren't physical keys (e.g. the knob slots) are left
    /// alone. Changes already queued are replaced.
    pub fn load_profile(&mut self, profile: &Profile) {
        for layer in 0..crate::LAYERS.min(profile.keymap.layers.len()) {
            for kd in crate::layout::KEYS.iter() {
                if let Some(code) = profile.keymap.layers[layer].get(kd.slot()) {
                    self.set_key(layer as u8, kd.id, *code);
                }
            }
        }
        self.set_macros(profile.macros.clone());
    }

    fn push(&mut self, change: PendingChange) {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        self.changes.push(QueuedChange { id, change });
    }

    pub fn undo(&mut self, id: u64) {
        self.changes.retain(|c| c.id != id);
    }

    pub fn discard(&mut self) {
        self.changes.clear();
    }

    /// A change verified on the board: drop it and advance `base`.
    pub fn land(&mut self, id: u64) {
        let Some(i) = self.changes.iter().position(|c| c.id == id) else {
            return;
        };
        let landed = self.changes.remove(i);
        if let Some(base) = self.base.as_mut() {
            apply(base, &landed.change);
        }
    }

    /// Base with every pending change applied: what the UI shows.
    pub fn working(&self) -> Option<Snapshot> {
        let mut snap = self.base.clone()?;
        for c in &self.changes {
            apply(&mut snap, &c.change);
        }
        Some(snap)
    }

    /// True when the board no longer matches the base the edits were made
    /// against (someone changed it elsewhere): the write flow must stop
    /// with `RcError::Conflict`. Macro names are ignored (the board has
    /// none) and so is lighting.
    pub fn conflicts_with(&self, board: &Snapshot) -> bool {
        let Some(base) = &self.base else {
            return false;
        };
        let steps = |ms: &[Macro]| padded(ms).into_iter().map(|m| m.steps).collect::<Vec<_>>();
        base.fingerprint != board.fingerprint
            || base.keymap != board.keymap
            || steps(&base.macros) != steps(&board.macros)
    }

    /// Key ids changed on a layer (for the blue dots).
    pub fn changed_keys(&self, layer: u8) -> Vec<String> {
        self.changes
            .iter()
            .filter_map(|c| match &c.change {
                PendingChange::SetKey {
                    layer: l, key_id, ..
                } if *l == layer => Some(key_id.clone()),
                _ => None,
            })
            .collect()
    }
}

fn apply(snap: &mut Snapshot, change: &PendingChange) {
    match change {
        PendingChange::SetKey {
            layer, key_id, to, ..
        } => {
            if let (Some(slot), Some(l)) =
                (slot_of(key_id), snap.keymap.layers.get_mut(*layer as usize))
            {
                if let Some(c) = l.get_mut(slot) {
                    *c = *to;
                }
            }
        }
        PendingChange::SetMacros { to, .. } => snap.macros = to.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fingerprint::DeviceFingerprint;
    use crate::keymap::Keymap;
    use crate::macros::MacroStep;

    const ESC: Keycode = Keycode(0x0029);
    const CAPS: Keycode = Keycode(0x0039);
    const A: Keycode = Keycode(0x0004);

    fn base() -> Snapshot {
        let mut keymap = Keymap::default();
        keymap.layers[0] = crate::layout::default_layer0();
        Snapshot {
            fingerprint: DeviceFingerprint::expected_wired(),
            keymap,
            macros: vec![Macro::default(); 16],
            lighting: None,
        }
    }

    fn mac(text: &str) -> Vec<Macro> {
        vec![Macro {
            name: "m".into(),
            steps: vec![MacroStep::Text(text.into())],
        }]
    }

    #[test]
    fn set_key_records_from() {
        let mut q = ChangeQueue::new(base());
        q.set_key(0, "Caps", ESC);
        assert_eq!(q.len(), 1);
        assert_eq!(
            q.changes[0].change,
            PendingChange::SetKey {
                layer: 0,
                key_id: "Caps".into(),
                from: CAPS,
                to: ESC
            }
        );
        assert_eq!(q.changed_keys(0), vec!["Caps".to_string()]);
        assert!(q.changed_keys(1).is_empty());
    }

    #[test]
    fn second_edit_collapses() {
        let mut q = ChangeQueue::new(base());
        q.set_key(0, "Caps", ESC);
        q.set_key(0, "Tab", A);
        let id = q.changes[0].id;
        q.set_key(0, "Caps", A);
        assert_eq!(q.len(), 2);
        assert_eq!(q.changes[0].id, id, "keeps id and position");
        assert!(matches!(
            q.changes[0].change,
            PendingChange::SetKey {
                from: CAPS,
                to: A,
                ..
            }
        ));
    }

    #[test]
    fn back_to_base_removes() {
        let mut q = ChangeQueue::new(base());
        q.set_key(0, "Caps", ESC);
        q.set_key(0, "Caps", CAPS);
        assert!(q.is_empty());
        // Setting a key to what it already is queues nothing.
        q.set_key(0, "Caps", CAPS);
        assert!(q.is_empty());
    }

    #[test]
    fn same_key_other_layer_is_separate() {
        let mut q = ChangeQueue::new(base());
        q.set_key(0, "Caps", ESC);
        q.set_key(2, "Caps", ESC);
        assert_eq!(q.len(), 2);
    }

    #[test]
    fn unknown_key_or_layer_ignored() {
        let mut q = ChangeQueue::new(base());
        q.set_key(0, "Nope", ESC);
        q.set_key(9, "Caps", ESC);
        assert!(q.is_empty());
    }

    #[test]
    fn ids_unique_and_increasing() {
        let mut q = ChangeQueue::new(base());
        q.set_key(0, "Caps", ESC);
        q.undo(q.changes[0].id);
        q.set_key(0, "Tab", ESC);
        q.set_key(0, "Caps", ESC);
        assert_eq!(
            q.changes.iter().map(|c| c.id).collect::<Vec<_>>(),
            vec![2, 3]
        );
        // A default (deserialized-empty) queue still starts at 1.
        let mut d = ChangeQueue {
            base: Some(base()),
            ..Default::default()
        };
        d.set_key(0, "Caps", ESC);
        assert_eq!(d.changes[0].id, 1);
    }

    #[test]
    fn working_applies_all() {
        let mut q = ChangeQueue::new(base());
        q.set_key(0, "Caps", ESC);
        q.set_key(1, "Esc", A);
        q.set_macros(mac("hi"));
        let w = q.working().unwrap();
        assert_eq!(w.keymap.get_key(0, "Caps"), Some(ESC));
        assert_eq!(w.keymap.get_key(1, "Esc"), Some(A));
        assert_eq!(w.macros.len(), 16);
        assert_eq!(w.macros[0], mac("hi")[0]);
        // Base untouched.
        assert_eq!(
            q.base.as_ref().unwrap().keymap.get_key(0, "Caps"),
            Some(CAPS)
        );
        assert_eq!(ChangeQueue::default().working(), None);
    }

    #[test]
    fn land_advances_base() {
        let mut q = ChangeQueue::new(base());
        q.set_key(0, "Caps", ESC);
        q.set_key(0, "Tab", A);
        let before = q.working();
        let first = q.changes[0].id;
        q.land(first);
        assert_eq!(q.len(), 1);
        let b = q.base.as_ref().unwrap();
        assert_eq!(b.keymap.get_key(0, "Caps"), Some(ESC));
        assert_eq!(b.keymap.get_key(0, "Tab"), Some(Keycode(0x002B)));
        // Working view is unchanged by landing.
        assert_eq!(q.working(), before);
        // A board that holds the landed change is not a conflict.
        let mut board = base();
        board
            .keymap
            .set(0, crate::layout::key("Caps").unwrap().slot(), ESC);
        assert!(!q.conflicts_with(&board));
        // Setting Caps back to Caps is now a change (base moved).
        q.set_key(0, "Caps", CAPS);
        assert_eq!(q.len(), 2);
        // Landing an unknown id does nothing.
        q.land(999);
        assert_eq!(q.len(), 2);
    }

    #[test]
    fn macros_collapse_and_cancel() {
        let mut q = ChangeQueue::new(base());
        q.set_macros(mac("a"));
        q.set_key(0, "Caps", ESC);
        q.set_macros(mac("b"));
        assert_eq!(q.len(), 2);
        assert!(matches!(&q.changes[0].change,
            PendingChange::SetMacros { to, .. } if to[0] == mac("b")[0] && to.len() == 16));
        q.set_macros(vec![]);
        assert_eq!(q.len(), 1);
        let id = q.changes[0].id;
        q.set_macros(mac("c"));
        let mid = q.changes[1].id;
        q.land(mid);
        assert_eq!(q.base.as_ref().unwrap().macros[0], mac("c")[0]);
        assert_eq!(q.changes[0].id, id);
    }

    #[test]
    fn undo_and_discard() {
        let mut q = ChangeQueue::new(base());
        q.set_key(0, "Caps", ESC);
        q.set_key(0, "Tab", ESC);
        q.undo(q.changes[0].id);
        assert_eq!(q.changed_keys(0), vec!["Tab".to_string()]);
        q.discard();
        assert!(q.is_empty());
        assert_eq!(q.working(), q.base.clone());
    }

    #[test]
    fn conflicts() {
        let q = ChangeQueue::new(base());
        assert!(!q.conflicts_with(&base()));
        let mut b = base();
        b.keymap.set(0, 0, A);
        assert!(q.conflicts_with(&b));
        let mut b = base();
        b.macros = mac("x");
        assert!(q.conflicts_with(&b));
        // Names and padding don't count.
        let mut b = base();
        b.macros = vec![];
        assert!(!q.conflicts_with(&b));
        assert!(!ChangeQueue::default().conflicts_with(&base()));
    }

    #[test]
    fn load_profile_expands() {
        let mut target = base();
        let caps = crate::layout::key("Caps").unwrap().slot();
        target.keymap.set(0, caps, ESC);
        target.keymap.set(2, caps, Keycode::mo(1));
        target.macros = mac("p");
        // A non-physical slot difference is ignored.
        target.keymap.set(0, 127, A);
        let p = Profile::from_snapshot("P", &target, "2026-12-02T00:00:00Z");
        let mut q = ChangeQueue::new(base());
        q.set_key(0, "Tab", A); // will be reverted by the profile
        q.load_profile(&p);
        assert_eq!(q.len(), 3, "{:#?}", q.changes);
        let w = q.working().unwrap();
        assert_eq!(w.keymap.get_key(0, "Caps"), Some(ESC));
        assert_eq!(w.keymap.get_key(2, "Caps"), Some(Keycode::mo(1)));
        assert_eq!(w.keymap.get_key(0, "Tab"), Some(Keycode(0x002B)));
        assert_eq!(w.macros[0].steps, mac("p")[0].steps);
    }

    #[test]
    fn serde_round_trip() {
        let mut q = ChangeQueue::new(base());
        q.set_key(0, "Caps", ESC);
        q.set_macros(mac("hi"));
        let s = serde_json::to_string(&q).unwrap();
        let back: ChangeQueue = serde_json::from_str(&s).unwrap();
        assert_eq!(back, q);
        assert_eq!(q.view().changes.len(), 2);
    }
}
