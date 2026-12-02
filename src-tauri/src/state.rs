use raincheck_core::{ChangeQueue, ConnectionStatus, Settings};
use std::sync::Mutex;

/// Backend state shared by commands. Workstream B extends this with the
/// I/O thread handle and persistence.
pub struct AppState {
    pub status: Mutex<ConnectionStatus>,
    pub queue: Mutex<ChangeQueue>,
    pub settings: Mutex<Settings>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            status: Mutex::new(ConnectionStatus::Disconnected),
            queue: Mutex::new(ChangeQueue::default()),
            settings: Mutex::new(Settings::default()),
        }
    }
}
