//! The queue of changes waiting to be written. Workstream A owns this file.
//!
//! Rules (spec "Change queue and safe writes" + review change 8):
//! - editing the same key twice collapses into one change;
//! - setting a key back to its base value removes the change;
//! - `land(id)` is called by the write flow as each change verifies: it
//!   removes the change AND advances the base snapshot, so a partial write
//!   never looks like a conflict.

use crate::api::Snapshot;
use crate::keycode::Keycode;
use crate::macros::Macro;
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

impl ChangeQueue {
    pub fn new(base: Snapshot) -> Self {
        Self {
            base: Some(base),
            changes: Vec::new(),
            next_id: 1,
        }
    }

    /// Queue a key change (collapsing / cancelling as above).
    /// SCAFFOLD: no collapsing yet.
    pub fn set_key(&mut self, layer: u8, key_id: &str, to: Keycode) {
        let from = self
            .base
            .as_ref()
            .and_then(|b| b.keymap.get_key(layer as usize, key_id))
            .unwrap_or(Keycode::NO);
        self.push(PendingChange::SetKey {
            layer,
            key_id: key_id.to_string(),
            from,
            to,
        });
    }

    /// Queue a replacement of all macros. SCAFFOLD.
    pub fn set_macros(&mut self, to: Vec<Macro>) {
        let from = self
            .base
            .as_ref()
            .map(|b| b.macros.clone())
            .unwrap_or_default();
        self.push(PendingChange::SetMacros { from, to });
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
    /// SCAFFOLD: workstream A implements advancing the base.
    pub fn land(&mut self, id: u64) {
        self.undo(id);
    }

    /// Base with every pending change applied: what the UI shows.
    /// SCAFFOLD: workstream A implements.
    pub fn working(&self) -> Option<Snapshot> {
        self.base.clone()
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
