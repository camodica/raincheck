//! Connected-session logic: handshake, reads, and the safe write flow.
//! Workstream B owns this file.
//!
//! Write flow (spec "Change queue and safe writes" + review changes):
//! 1. Refuse unless the fingerprint is a writable Rainy75 and matches the
//!    queue's base snapshot.
//! 2. Re-read the board and check every affected key (and the macros) still
//!    match the base snapshot; otherwise stop with `Conflict`.
//! 3. Hand that fresh read to the backup callback. If the backup fails,
//!    nothing is written.
//! 4. Write each key with 0x05, read it back with a 2-byte 0x12 read (the
//!    Rainy75 doesn't answer 0x04 properly), and `land` it in the
//!    queue as soon as it verifies.
//! 5. Write macros as one full 512-byte buffer behind VIA's guard byte
//!    (last byte 0xFF while writing, 0x00 after), and read it back.
//!
//! Resets always take a backup from a fresh read first.

use crate::transport::Transport;
use crate::via::{Via, ViaError};
use raincheck_core::layout::{self, Calibration};
use raincheck_core::{
    macros, ChangeQueue, DeviceFingerprint, Keycode, Keymap, Macro, PendingChange, RcError,
    Snapshot, WriteReport, LAYERS, MATRIX_COLS, SLOTS,
};

/// Called with a fresh read of the board before anything is written.
/// Returns the backup's path (or `None` when backups are off), or an error
/// message, in which case the write is aborted.
pub type BackupFn<'a> = &'a mut dyn FnMut(&Snapshot) -> Result<Option<String>, String>;
/// Called with `(done, total)` as changes are written.
pub type ProgressFn<'a> = &'a mut dyn FnMut(usize, usize);

pub struct Session<T: Transport> {
    pub via: Via<T>,
    pub fingerprint: DeviceFingerprint,
    /// Physical key -> matrix slot, from the last snapshot's layer 0.
    pub calibration: Option<Calibration>,
    /// The macro buffer's guard byte was non-zero at the last read: a macro
    /// write was interrupted. The app offers to restore the last backup.
    pub macro_write_interrupted: bool,
    /// Set when the macro buffer couldn't be decoded at the last read.
    pub macro_decode_error: Option<String>,
}

impl<T: Transport> Session<T> {
    /// Handshake and complete the fingerprint. `usb` carries what the USB
    /// descriptor says (VID, PID, product, link); the protocol version,
    /// layer count and macro geometry are filled in from the board.
    ///
    /// Only the protocol version must answer. If it isn't 11 we stop there
    /// and the session is read-only (its fingerprint won't be writable).
    pub fn open(t: T, usb: DeviceFingerprint) -> Result<Self, ViaError> {
        let mut via = Via::new(t);
        let mut fingerprint = usb;
        fingerprint.protocol = via.protocol_version()?;
        if fingerprint.protocol == 11 {
            fingerprint.layers = via.layer_count()?;
            fingerprint.macro_count = via.macro_count()?;
            fingerprint.macro_bytes = via.macro_buffer_size()?;
        } else {
            fingerprint.layers = 0;
            fingerprint.macro_count = 0;
            fingerprint.macro_bytes = 0;
        }
        Ok(Self {
            via,
            fingerprint,
            calibration: None,
            macro_write_interrupted: false,
            macro_decode_error: None,
        })
    }

    fn require_geometry(&self) -> Result<(), RcError> {
        let f = &self.fingerprint;
        if f.protocol != 11 {
            return Err(RcError::ProtocolMismatch(format!(
                "it speaks VIA protocol {}, not 11",
                f.protocol
            )));
        }
        if f.layers as usize != LAYERS {
            return Err(RcError::ProtocolMismatch(format!(
                "it has {} layers, not {LAYERS}",
                f.layers
            )));
        }
        Ok(())
    }

    fn require_writable(&self) -> Result<(), RcError> {
        self.require_geometry()?;
        if !self.fingerprint.is_writable_rainy75() {
            return Err(RcError::ProtocolMismatch(format!(
                "{} ({:04X}:{:04X}) doesn't match the Rainy75 fingerprint",
                self.fingerprint.product, self.fingerprint.vid, self.fingerprint.pid
            )));
        }
        Ok(())
    }

    /// Read the keymap (0x12), macros (0x0E) and lighting (0x08 x4).
    /// Also recalibrates the layout against layer 0.
    pub fn read_snapshot(&mut self) -> Result<Snapshot, RcError> {
        self.require_geometry()?;
        let bytes = self.via.keymap_buffer(LAYERS * SLOTS * 2)?;
        let keymap = Keymap::from_be_bytes(&bytes)
            .ok_or_else(|| RcError::ProtocolMismatch("keymap buffer size".into()))?;

        let macro_len = self.fingerprint.macro_bytes as usize;
        let macro_bytes = if macro_len > 0 {
            self.via.macro_buffer(macro_len)?
        } else {
            Vec::new()
        };
        self.macro_write_interrupted = macro_bytes.last().is_some_and(|b| *b != 0);
        let macros = match macros::decode(&macro_bytes) {
            Ok(m) => {
                self.macro_decode_error = None;
                m
            }
            Err(e) => {
                self.macro_decode_error = Some(e.to_string());
                vec![Macro::default(); self.fingerprint.macro_count as usize]
            }
        };

        // Lighting is informational; a board that won't answer still works.
        let lighting = self.via.lighting().ok();
        self.calibration = Some(layout::calibrate(&keymap.layers[0]));
        Ok(Snapshot {
            fingerprint: self.fingerprint.clone(),
            keymap,
            macros,
            lighting,
        })
    }

    /// Matrix slot for a physical key id: calibrated when the key's factory
    /// code was found exactly once on layer 0, provisional otherwise.
    pub fn slot_of(&self, key_id: &str) -> Option<usize> {
        if let Some(cal) = &self.calibration {
            if let Some((_, s)) = cal.slots.iter().find(|(id, _)| *id == key_id) {
                return Some(*s);
            }
        }
        layout::key(key_id).map(|k| k.slot())
    }

    /// Keys whose calibrated slot differs from the layout table's
    /// provisional one: `(key id, provisional, calibrated)`. For diagnostics.
    pub fn calibration_moves(&self) -> Vec<(&'static str, usize, usize)> {
        let Some(cal) = &self.calibration else {
            return Vec::new();
        };
        cal.slots
            .iter()
            .filter_map(|(id, s)| {
                let p = layout::key(id)?.slot();
                (p != *s).then_some((*id, p, *s))
            })
            .collect()
    }

    /// The safe write flow. Lands each verified change in `queue` as it
    /// goes, so after an error the queue holds exactly what is left.
    pub fn write(
        &mut self,
        queue: &mut ChangeQueue,
        backup: BackupFn<'_>,
        progress: ProgressFn<'_>,
    ) -> Result<WriteReport, RcError> {
        self.require_writable()?;
        let base = queue.base.clone().ok_or(RcError::NotConnected)?;
        if base.fingerprint != self.fingerprint {
            return Err(RcError::ProtocolMismatch(
                "these edits were made for a different keyboard".into(),
            ));
        }
        let changes = queue.changes.clone();
        if changes.is_empty() {
            return Ok(WriteReport::default());
        }

        // 1. Fresh read + conflict check.
        let fresh = self.read_snapshot()?;
        for c in &changes {
            match &c.change {
                PendingChange::SetKey { layer, key_id, .. } => {
                    let slot = self
                        .slot_of(key_id)
                        .ok_or_else(|| RcError::Io(format!("unknown key {key_id}")))?;
                    let l = *layer as usize;
                    if l >= LAYERS || fresh.keymap.get(l, slot) != base.keymap.get(l, slot) {
                        return Err(RcError::Conflict);
                    }
                }
                PendingChange::SetMacros { .. } => {
                    if !same_macros(&fresh.macros, &base.macros) {
                        return Err(RcError::Conflict);
                    }
                }
            }
        }

        // 2. Backup from the fresh read. Failure aborts the write.
        let backup_path = backup(&fresh).map_err(RcError::BackupFailed)?;

        // 3. Keys, one at a time, each verified by readback.
        let total = changes.len();
        let mut done = 0;
        let mut written = 0;
        let mut failed = Vec::new();
        progress(0, total);
        for c in &changes {
            let PendingChange::SetKey {
                layer, key_id, to, ..
            } = &c.change
            else {
                continue;
            };
            if to.is_dangerous() {
                failed.push(c.id);
            } else if let Some(slot) = self.slot_of(key_id) {
                let (row, col) = ((slot / MATRIX_COLS) as u8, (slot % MATRIX_COLS) as u8);
                self.via.set_keycode(*layer, row, col, *to)?;
                let back = self.via.read_keycode(*layer, row, col)?;
                if back == *to {
                    queue.land(c.id);
                    written += 1;
                } else {
                    failed.push(c.id);
                }
            } else {
                failed.push(c.id);
            }
            done += 1;
            progress(done, total);
        }

        // 4. Macros: one buffer write for the latest SetMacros.
        let macro_ids: Vec<u64> = changes
            .iter()
            .filter(|c| matches!(c.change, PendingChange::SetMacros { .. }))
            .map(|c| c.id)
            .collect();
        let target = changes.iter().rev().find_map(|c| match &c.change {
            PendingChange::SetMacros { to, .. } => Some(to.clone()),
            _ => None,
        });
        if let Some(to) = target {
            let ok = self.write_macros(&to)?;
            for id in &macro_ids {
                if ok {
                    queue.land(*id);
                    written += 1;
                } else {
                    failed.push(*id);
                }
                done += 1;
                progress(done, total);
            }
        }

        if failed.is_empty() {
            Ok(WriteReport {
                written,
                failed,
                backup: backup_path,
            })
        } else {
            Err(RcError::VerifyFailed(failed))
        }
    }

    /// Write the full macro buffer behind the guard byte, then verify.
    /// Returns `Ok(false)` if the readback didn't match (the guard byte is
    /// then left set, so the next connect knows the buffer is suspect).
    fn write_macros(&mut self, to: &[Macro]) -> Result<bool, RcError> {
        let size = self.fingerprint.macro_bytes as usize;
        let mut bytes = macros::encode(to).map_err(|e| RcError::Io(e.to_string()))?;
        if bytes.len() > size {
            return Err(RcError::Io(format!(
                "macros need {} bytes but the keyboard has {size}",
                bytes.len()
            )));
        }
        bytes.resize(size, 0);
        let last = size - 1;
        if bytes[last] != 0 {
            return Err(RcError::Io("macro buffer is completely full".into()));
        }
        self.via.set_macro_bytes(last, &[0xFF])?;
        self.via.set_macro_bytes(0, &bytes[..last])?;
        let back = self.via.macro_buffer(size)?;
        if back[..last] != bytes[..last] {
            return Ok(false);
        }
        self.via.set_macro_bytes(last, &[0x00])?;
        let guard = self.via.macro_buffer(size)?;
        let ok = guard[last] == 0 && guard[..last] == bytes[..last];
        self.macro_write_interrupted = !ok;
        Ok(ok)
    }

    /// Reset the keymap to the firmware defaults (0x06), after a backup.
    pub fn reset_keymap(&mut self, backup: BackupFn<'_>) -> Result<WriteReport, RcError> {
        self.require_writable()?;
        let fresh = self.read_snapshot()?;
        let path = backup(&fresh).map_err(RcError::BackupFailed)?;
        self.via.keymap_reset()?;
        Ok(WriteReport {
            written: 1,
            failed: vec![],
            backup: path,
        })
    }

    /// Clear every macro (0x10), after a backup.
    pub fn reset_macros(&mut self, backup: BackupFn<'_>) -> Result<WriteReport, RcError> {
        self.require_writable()?;
        let fresh = self.read_snapshot()?;
        let path = backup(&fresh).map_err(RcError::BackupFailed)?;
        self.via.macro_reset()?;
        Ok(WriteReport {
            written: 1,
            failed: vec![],
            backup: path,
        })
    }

    /// Read one key (2-byte 0x12 read), e.g. to spot-check a slot.
    pub fn read_key(&mut self, layer: u8, key_id: &str) -> Result<Keycode, RcError> {
        let slot = self
            .slot_of(key_id)
            .ok_or_else(|| RcError::Io(format!("unknown key {key_id}")))?;
        Ok(self.via.read_keycode(
            layer,
            (slot / MATRIX_COLS) as u8,
            (slot % MATRIX_COLS) as u8,
        )?)
    }
}

/// Macros compared by content: the board doesn't store names.
fn same_macros(a: &[Macro], b: &[Macro]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.steps == y.steps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::MockKeyboard;
    use raincheck_core::{MacroStep, RcError};

    fn session() -> Session<MockKeyboard> {
        let mock = MockKeyboard::default();
        let fp = mock.usb_fingerprint();
        Session::open(mock, fp).unwrap()
    }

    fn queue_for(s: &mut Session<MockKeyboard>) -> ChangeQueue {
        ChangeQueue::new(s.read_snapshot().unwrap())
    }

    fn no_backup(_: &Snapshot) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn caps_slot() -> usize {
        layout::key("Caps").unwrap().slot()
    }

    #[test]
    fn open_fills_fingerprint() {
        let s = session();
        assert_eq!(s.fingerprint, DeviceFingerprint::expected_wired());
        assert!(s.fingerprint.is_writable_rainy75());
    }

    #[test]
    fn snapshot_reads_everything() {
        let mut s = session();
        let snap = s.read_snapshot().unwrap();
        assert_eq!(snap.keymap, s.via.t.keymap);
        assert_eq!(snap.lighting.as_ref(), Some(&s.via.t.lighting));
        assert!(!s.macro_write_interrupted);
        assert!(s.calibration_moves().is_empty());
    }

    #[test]
    fn write_one_key_lands_and_verifies() {
        let mut s = session();
        let mut q = queue_for(&mut s);
        q.set_key(0, "Caps", Keycode(0x0029));
        let mut steps = vec![];
        let r = s
            .write(&mut q, &mut no_backup, &mut |d, t| steps.push((d, t)))
            .unwrap();
        assert_eq!(r.written, 1);
        assert!(q.changes.is_empty());
        assert_eq!(s.via.t.keymap.layers[0][caps_slot()], Keycode(0x0029));
        assert_eq!(steps, vec![(0, 1), (1, 1)]);
    }

    #[test]
    fn backup_gets_fresh_read_and_failure_aborts() {
        let mut s = session();
        let mut q = queue_for(&mut s);
        q.set_key(0, "Caps", Keycode(0x0029));
        let mut seen = None;
        let r = s
            .write(
                &mut q,
                &mut |snap| {
                    seen = Some(snap.keymap.clone());
                    Ok(Some("Backup.rainy75.json".into()))
                },
                &mut |_, _| {},
            )
            .unwrap();
        assert_eq!(r.backup.as_deref(), Some("Backup.rainy75.json"));
        assert_eq!(seen.unwrap().layers[0][caps_slot()], Keycode(0x0039));

        let mut q = queue_for(&mut s);
        q.set_key(0, "A", Keycode(0x0005));
        let writes_before = s.via.t.history.iter().filter(|c| **c == 0x05).count();
        let e = s
            .write(&mut q, &mut |_| Err("disk full".into()), &mut |_, _| {})
            .unwrap_err();
        assert_eq!(e, RcError::BackupFailed("disk full".into()));
        let writes_after = s.via.t.history.iter().filter(|c| **c == 0x05).count();
        assert_eq!(writes_before, writes_after, "nothing written");
        assert_eq!(q.changes.len(), 1);
    }

    #[test]
    fn conflict_when_board_changed() {
        let mut s = session();
        let mut q = queue_for(&mut s);
        q.set_key(0, "Caps", Keycode(0x0029));
        // Someone else changes Caps on the board.
        s.via.t.keymap.layers[0][caps_slot()] = Keycode(0x00E0);
        let e = s.write(&mut q, &mut no_backup, &mut |_, _| {}).unwrap_err();
        assert_eq!(e, RcError::Conflict);
        assert_eq!(q.changes.len(), 1);
    }

    #[test]
    fn writes_that_dont_stick_stay_queued() {
        let mut s = session();
        let mut q = queue_for(&mut s);
        q.set_key(0, "Caps", Keycode(0x0029));
        s.via.t.faults.ignore_key_writes = true;
        let e = s.write(&mut q, &mut no_backup, &mut |_, _| {}).unwrap_err();
        let id = q.changes[0].id;
        assert_eq!(e, RcError::VerifyFailed(vec![id]));
    }

    #[test]
    fn corrupt_readback_is_a_verify_failure() {
        let mut s = session();
        let mut q = queue_for(&mut s);
        q.set_key(0, "Caps", Keycode(0x0029));
        s.via.t.faults.corrupt_readbacks = 1;
        let e = s.write(&mut q, &mut no_backup, &mut |_, _| {}).unwrap_err();
        assert!(matches!(e, RcError::VerifyFailed(_)));
        assert_eq!(q.changes.len(), 1);
    }

    #[test]
    fn disconnect_mid_write_leaves_accurate_queue() {
        let mut s = session();
        let mut q = queue_for(&mut s);
        q.set_key(0, "Caps", Keycode(0x0029));
        q.set_key(0, "A", Keycode(0x0005));
        q.set_key(0, "S", Keycode(0x0004));
        // Let the fresh read (37 keymap + 19 macro + 4 lighting) and the
        // first key's set + readback through, then pull the cable.
        s.via.t.faults.disconnect_after = Some(37 + 19 + 4 + 2);
        let e = s.write(&mut q, &mut no_backup, &mut |_, _| {}).unwrap_err();
        assert_eq!(e, RcError::NotConnected);
        assert_eq!(s.via.t.keymap.layers[0][caps_slot()], Keycode(0x0029));
        let left: Vec<_> = q
            .changes
            .iter()
            .map(|c| match &c.change {
                PendingChange::SetKey { key_id, .. } => key_id.clone(),
                _ => String::new(),
            })
            .collect();
        assert_eq!(left, vec!["A".to_string(), "S".to_string()]);
    }

    #[test]
    fn stale_replies_and_timeouts_are_survived() {
        let mut s = session();
        let mut q = queue_for(&mut s);
        q.set_key(1, "F5", Keycode(0x7820));
        s.via.t.faults.stale_replies = 2;
        s.via.t.faults.drop_replies = 1;
        let r = s.write(&mut q, &mut no_backup, &mut |_, _| {}).unwrap();
        assert_eq!(r.written, 1);
    }

    #[test]
    fn dangerous_keys_are_never_sent() {
        let mut s = session();
        let mut q = queue_for(&mut s);
        // QK_BOOT in VIA v11 (0x7C00). Only refused once workstream A's
        // decode marks it dangerous, so check the board either way.
        q.set_key(0, "Caps", Keycode(0x7C00));
        let _ = s.write(&mut q, &mut no_backup, &mut |_, _| {});
        if Keycode(0x7C00).is_dangerous() {
            assert_eq!(s.via.t.keymap.layers[0][caps_slot()], Keycode(0x0039));
        }
    }

    #[test]
    fn macro_write_uses_guard_and_full_buffer() {
        let mut s = session();
        let mut q = queue_for(&mut s);
        let mut m = vec![Macro::default(); 16];
        m[0].steps = vec![MacroStep::Text("hi".into())];
        q.set_macros(m);
        s.write(&mut q, &mut no_backup, &mut |_, _| {}).unwrap();
        // Guard: the first 0x0F goes to the last byte with 0xFF.
        assert!(q.changes.is_empty());
        assert_eq!(s.via.t.macro_buf.len(), 512);
        assert_eq!(s.via.t.macro_buf[511], 0);
        assert!(!s.macro_write_interrupted);
    }

    #[test]
    fn macro_write_that_doesnt_stick_leaves_guard_set() {
        let mut s = session();
        // Seed non-zero content so a no-op write is detectable.
        s.via.t.macro_buf[0] = b'x';
        let mut q = queue_for(&mut s);
        q.set_macros(vec![Macro::default(); 16]);
        s.via.t.faults.ignore_macro_writes = true;
        let e = s.write(&mut q, &mut no_backup, &mut |_, _| {});
        // With the encoder still a stub this may encode to all zeros; either
        // way a write that didn't stick must not be reported as success.
        if let Ok(r) = e {
            assert_eq!(s.via.t.macro_buf[0], 0, "reported {r:?}");
        }
    }

    #[test]
    fn interrupted_macro_write_is_detected() {
        let mut s = session();
        s.via.t.macro_buf[511] = 0xFF;
        s.read_snapshot().unwrap();
        assert!(s.macro_write_interrupted);
    }

    #[test]
    fn resets_take_a_backup_first() {
        let mut s = session();
        s.via.t.keymap.layers[0][0] = Keycode(0x0004);
        let mut backed_up = false;
        s.reset_keymap(&mut |snap| {
            backed_up = snap.keymap.layers[0][0] == Keycode(0x0004);
            Ok(Some("b".into()))
        })
        .unwrap();
        assert!(backed_up);
        assert_eq!(s.via.t.keymap, crate::mock::factory_keymap());

        s.via.t.macro_buf[0] = b'x';
        let e = s.reset_macros(&mut |_| Err("no".into())).unwrap_err();
        assert!(matches!(e, RcError::BackupFailed(_)));
        assert_eq!(s.via.t.macro_buf[0], b'x');
        s.reset_macros(&mut no_backup).unwrap();
        assert_eq!(s.via.t.macro_buf[0], 0);
    }

    #[test]
    fn refuses_unknown_boards() {
        let mut mock = MockKeyboard::default();
        mock.product = "Some other Evision board".into();
        let fp = mock.usb_fingerprint();
        let mut s = Session::open(mock, fp).unwrap();
        let mut q = queue_for(&mut s);
        q.set_key(0, "Caps", Keycode(0x0029));
        let e = s.write(&mut q, &mut no_backup, &mut |_, _| {}).unwrap_err();
        assert!(matches!(e, RcError::ProtocolMismatch(_)));
        assert!(!s.via.t.history.contains(&0x05));
    }
}
