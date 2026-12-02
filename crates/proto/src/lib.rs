//! VIA protocol for the Rainy75, written sans-I/O.
//!
//! Workstream B owns this crate. `crates/device` supplies a real
//! `Transport` over hidapi; `MockKeyboard` is a byte-level fake of the
//! firmware used by tests and by the UI's demo mode.

pub mod mock;
pub mod session;
pub mod transport;
pub mod via;

pub use mock::MockKeyboard;
pub use session::Session;
pub use transport::{Report, Transport, TransportError, REPORT_LEN};
