//! Connected-session logic: handshake, reads, and the safe write flow.
//! Workstream B owns this file.

use crate::transport::Transport;
use crate::via::{Via, ViaError};
use raincheck_core::{ChangeQueue, DeviceFingerprint, RcError, Snapshot, WriteReport};

pub struct Session<T: Transport> {
    pub via: Via<T>,
    pub fingerprint: DeviceFingerprint,
}

impl<T: Transport> Session<T> {
    /// Handshake and build the fingerprint. SCAFFOLD.
    pub fn open(t: T, fingerprint: DeviceFingerprint) -> Result<Self, ViaError> {
        let mut via = Via::new(t);
        let _ = via.protocol_version()?;
        Ok(Self { via, fingerprint })
    }

    /// Read keymap, macros and lighting. SCAFFOLD.
    pub fn read_snapshot(&mut self) -> Result<Snapshot, RcError> {
        Err(RcError::NotImplemented("read_snapshot".into()))
    }

    /// The safe write flow from the spec. Lands each verified change in
    /// `queue` as it goes. SCAFFOLD.
    pub fn write(
        &mut self,
        _queue: &mut ChangeQueue,
        _progress: &mut dyn FnMut(usize, usize),
    ) -> Result<WriteReport, RcError> {
        Err(RcError::NotImplemented("write".into()))
    }
}
