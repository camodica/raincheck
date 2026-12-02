//! The I/O thread: owns the device handle, serializes every request, and
//! polls for hotplug.

use crate::{Candidate, HidTransport};
use raincheck_core::{fingerprint::Link, ConnectionStatus, RcError, Snapshot};
use raincheck_proto::transport::BoxTransport;
use raincheck_proto::{Report, Session, Transport, TransportError};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Hotplug poll interval while nothing is connected.
pub const POLL_DISCONNECTED: Duration = Duration::from_secs(1);
/// Hotplug poll interval while a board is connected.
pub const POLL_CONNECTED: Duration = Duration::from_secs(3);

/// Where devices come from: hidapi in the app, a fake in tests.
pub trait DeviceSource: Send + 'static {
    fn scan(&mut self) -> Vec<Candidate>;
    fn open(&mut self, c: &Candidate) -> Result<BoxTransport, TransportError>;
}

/// The real source.
#[derive(Default)]
pub struct HidSource {
    api: Option<hidapi::HidApi>,
}

impl DeviceSource for HidSource {
    fn scan(&mut self) -> Vec<Candidate> {
        if self.api.is_none() {
            match hidapi::HidApi::new() {
                Ok(a) => self.api = Some(a),
                Err(e) => {
                    tracing::warn!("hidapi init failed: {e}");
                    return Vec::new();
                }
            }
        }
        let Some(api) = self.api.as_mut() else {
            return Vec::new();
        };
        if let Err(e) = api.refresh_devices() {
            tracing::warn!("hid enumeration failed: {e}");
            return Vec::new();
        }
        crate::enumerate(api)
    }

    fn open(&mut self, c: &Candidate) -> Result<BoxTransport, TransportError> {
        let api = self.api.as_ref().ok_or(TransportError::Disconnected)?;
        Ok(Box::new(HidTransport::open(api, c)?))
    }
}

/// What the I/O thread reports.
#[derive(Clone, Debug, PartialEq)]
pub enum DeviceEvent {
    Status(ConnectionStatus),
    /// A fresh read after connecting.
    Snapshot(Box<Snapshot>),
}

/// Wraps the transport and flags a lost device, so the thread rescans as
/// soon as a request fails instead of waiting for the next poll.
struct Watch {
    inner: BoxTransport,
    lost: Arc<AtomicBool>,
}

impl Watch {
    fn flag<T>(&self, r: Result<T, TransportError>) -> Result<T, TransportError> {
        if matches!(
            r,
            Err(TransportError::Disconnected) | Err(TransportError::Io(_))
        ) {
            self.lost.store(true, Ordering::SeqCst);
        }
        r
    }
}

impl Transport for Watch {
    fn send(&mut self, report: &Report) -> Result<(), TransportError> {
        let r = self.inner.send(report);
        self.flag(r)
    }
    fn recv(&mut self, timeout_ms: u32) -> Result<Report, TransportError> {
        let r = self.inner.recv(timeout_ms);
        self.flag(r)
    }
    fn drain(&mut self) {
        self.inner.drain()
    }
}

/// State owned by the I/O thread. Jobs get `&mut IoCtx`.
pub struct IoCtx {
    pub session: Option<Session<BoxTransport>>,
    pub candidate: Option<Candidate>,
    pub status: ConnectionStatus,
    lost: Arc<AtomicBool>,
    /// Paths that failed to handshake; not retried until they disappear.
    failed: Vec<String>,
}

impl IoCtx {
    /// The open session, or `NotConnected`.
    pub fn session(&mut self) -> Result<&mut Session<BoxTransport>, RcError> {
        self.session.as_mut().ok_or(RcError::NotConnected)
    }
}

type Job = Box<dyn FnOnce(&mut IoCtx) + Send>;

enum Msg {
    Job(Job),
    Rescan,
    Shutdown,
}

/// Handle to the I/O thread. Cheap to clone; dropping the last handle
/// stops the thread.
#[derive(Clone)]
pub struct IoThread {
    tx: mpsc::Sender<Msg>,
    join: Arc<std::sync::Mutex<Option<JoinHandle<()>>>>,
}

impl IoThread {
    /// Start the thread. `events` is called on the I/O thread.
    pub fn spawn(
        source: impl DeviceSource,
        events: impl Fn(DeviceEvent) + Send + 'static,
        trace: bool,
    ) -> Self {
        Self::spawn_with(source, events, trace, POLL_DISCONNECTED, POLL_CONNECTED)
    }

    /// As `spawn`, with custom poll intervals (tests).
    pub fn spawn_with(
        mut source: impl DeviceSource,
        events: impl Fn(DeviceEvent) + Send + 'static,
        trace: bool,
        poll_disconnected: Duration,
        poll_connected: Duration,
    ) -> Self {
        let (tx, rx) = mpsc::channel::<Msg>();
        let join = std::thread::Builder::new()
            .name("raincheck-io".into())
            .spawn(move || {
                let mut ctx = IoCtx {
                    session: None,
                    candidate: None,
                    status: ConnectionStatus::Disconnected,
                    lost: Arc::new(AtomicBool::new(false)),
                    failed: Vec::new(),
                };
                let mut next_poll = Instant::now();
                loop {
                    let now = Instant::now();
                    if now >= next_poll {
                        let r = catch_unwind(AssertUnwindSafe(|| {
                            poll(&mut source, &mut ctx, &events, trace)
                        }));
                        if r.is_err() {
                            tracing::error!("panic while polling devices");
                            drop_session(&mut ctx, &events);
                        }
                        let every = if ctx.session.is_some() {
                            poll_connected
                        } else {
                            poll_disconnected
                        };
                        next_poll = Instant::now() + every;
                        continue;
                    }
                    match rx.recv_timeout(next_poll - now) {
                        Ok(Msg::Job(job)) => {
                            if catch_unwind(AssertUnwindSafe(|| job(&mut ctx))).is_err() {
                                tracing::error!("panic in I/O job; dropping the device");
                                drop_session(&mut ctx, &events);
                            }
                            if ctx.lost.load(Ordering::SeqCst) {
                                next_poll = Instant::now();
                            }
                        }
                        Ok(Msg::Rescan) => next_poll = Instant::now(),
                        Ok(Msg::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {}
                    }
                }
            })
            .expect("spawn I/O thread");
        Self {
            tx,
            join: Arc::new(std::sync::Mutex::new(Some(join))),
        }
    }

    /// Run `f` on the I/O thread and wait for its result. A panic inside
    /// `f` drops the device and comes back as an error.
    pub fn call<R: Send + 'static>(
        &self,
        f: impl FnOnce(&mut IoCtx) -> R + Send + 'static,
    ) -> Result<R, RcError> {
        let (rtx, rrx) = mpsc::sync_channel(1);
        self.tx
            .send(Msg::Job(Box::new(move |ctx| {
                let _ = rtx.send(f(ctx));
            })))
            .map_err(|_| RcError::Io("the device thread has stopped".into()))?;
        rrx.recv()
            .map_err(|_| RcError::Io("the device thread hit an error".into()))
    }

    /// Poll for devices now instead of waiting for the next tick.
    pub fn rescan(&self) {
        let _ = self.tx.send(Msg::Rescan);
    }

    /// Stop the thread and wait for it.
    pub fn shutdown(&self) {
        let _ = self.tx.send(Msg::Shutdown);
        if let Some(j) = self.join.lock().ok().and_then(|mut g| g.take()) {
            let _ = j.join();
        }
    }
}

fn set_status(ctx: &mut IoCtx, s: ConnectionStatus, events: &dyn Fn(DeviceEvent)) {
    if ctx.status != s {
        tracing::info!("connection: {s:?}");
        ctx.status = s.clone();
        events(DeviceEvent::Status(s));
    }
}

fn drop_session(ctx: &mut IoCtx, events: &dyn Fn(DeviceEvent)) {
    ctx.session = None;
    ctx.candidate = None;
    ctx.lost.store(false, Ordering::SeqCst);
    set_status(ctx, ConnectionStatus::Disconnected, events);
}

fn poll(source: &mut dyn DeviceSource, ctx: &mut IoCtx, events: &dyn Fn(DeviceEvent), trace: bool) {
    let found = source.scan();
    ctx.failed.retain(|p| found.iter().any(|c| &c.path == p));

    if let Some(cur) = &ctx.candidate {
        let present = found.iter().any(|c| c.path == cur.path);
        if present && !ctx.lost.load(Ordering::SeqCst) {
            return;
        }
        tracing::info!("device gone: {}", cur.product);
        drop_session(ctx, events);
    }

    let Some(best) = found.iter().find(|c| !ctx.failed.contains(&c.path)) else {
        if found.is_empty() {
            set_status(ctx, ConnectionStatus::Disconnected, events);
        }
        return;
    };
    let best = best.clone();

    if !best.is_rainy_vendor() {
        set_status(
            ctx,
            ConnectionStatus::Unsupported {
                product: best.product.clone(),
                reason: "This isn't a Wobkey Rainy75.".into(),
            },
            events,
        );
        return;
    }

    set_status(ctx, ConnectionStatus::Connecting, events);
    let usb = best.usb_fingerprint();
    let opened = source.open(&best).map(|t| {
        let lost = ctx.lost.clone();
        lost.store(false, Ordering::SeqCst);
        Box::new(Watch { inner: t, lost }) as BoxTransport
    });
    let session = opened
        .map_err(raincheck_proto::via::ViaError::from)
        .and_then(|t| Session::open(t, usb.clone()));
    let mut session = match session {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!("handshake with {} failed: {e}", best.product);
            ctx.failed.push(best.path.clone());
            let reason = if usb.link == Link::Dongle {
                "The 2.4 GHz receiver didn't answer. Plug in the USB cable to edit.".to_string()
            } else {
                format!("It didn't answer the VIA handshake ({e}).")
            };
            set_status(
                ctx,
                ConnectionStatus::Unsupported {
                    product: best.product.clone(),
                    reason,
                },
                events,
            );
            return;
        }
    };
    if trace {
        session.via.trace = Some(Box::new(trace_report));
    }

    let fp = session.fingerprint.clone();
    let status = if fp.link == Link::Dongle {
        ConnectionStatus::Dongle(fp.clone())
    } else if fp.is_writable_rainy75() {
        ConnectionStatus::Wired(fp.clone())
    } else {
        ctx.failed.push(best.path.clone());
        set_status(
            ctx,
            ConnectionStatus::Unsupported {
                product: best.product.clone(),
                reason: format!(
                    "It reports protocol {}, {} layers and {} macro bytes, which doesn't match a Rainy75.",
                    fp.protocol, fp.layers, fp.macro_bytes
                ),
            },
            events,
        );
        return;
    };

    match session.read_snapshot() {
        Ok(snap) => {
            ctx.session = Some(session);
            ctx.candidate = Some(best);
            set_status(ctx, status, events);
            events(DeviceEvent::Snapshot(Box::new(snap)));
        }
        Err(e) => {
            tracing::warn!("first read failed: {e}");
            // Try again on the next poll.
            set_status(ctx, ConnectionStatus::Disconnected, events);
        }
    }
}

/// HID trace logging. Macro buffer payloads are redacted: they can hold
/// typed text (spec "Diagnostics and trace logs redact the macro buffer").
fn trace_report(sent: bool, r: &Report) {
    use raincheck_proto::via::cmd;
    let dir = if sent { ">>" } else { "<<" };
    let shown = match r[0] {
        cmd::MACRO_GET_BUFFER | cmd::MACRO_SET_BUFFER => 4,
        _ => r.len(),
    };
    let hex: Vec<String> = r[..shown].iter().map(|b| format!("{b:02X}")).collect();
    let tail = if shown < r.len() {
        " [macro bytes redacted]"
    } else {
        ""
    };
    tracing::trace!(target: "raincheck::hid", "{dir} {}{tail}", hex.join(" "));
}

#[cfg(test)]
mod tests {
    use super::*;
    use raincheck_core::DeviceFingerprint;
    use raincheck_proto::MockKeyboard;
    use std::sync::Mutex;

    /// A mock board shared between the test and the I/O thread.
    #[derive(Clone)]
    struct Shared(Arc<Mutex<MockKeyboard>>);

    impl Transport for Shared {
        fn send(&mut self, r: &Report) -> Result<(), TransportError> {
            self.0.lock().unwrap().send(r)
        }
        fn recv(&mut self, t: u32) -> Result<Report, TransportError> {
            self.0.lock().unwrap().recv(t)
        }
        fn drain(&mut self) {
            self.0.lock().unwrap().drain()
        }
    }

    #[derive(Clone)]
    struct FakeSource {
        plugged: Arc<Mutex<Vec<(Candidate, Shared)>>>,
    }

    impl DeviceSource for FakeSource {
        fn scan(&mut self) -> Vec<Candidate> {
            self.plugged
                .lock()
                .unwrap()
                .iter()
                .map(|(c, _)| c.clone())
                .collect()
        }
        fn open(&mut self, c: &Candidate) -> Result<BoxTransport, TransportError> {
            self.plugged
                .lock()
                .unwrap()
                .iter()
                .find(|(x, _)| x == c)
                .map(|(_, s)| Box::new(s.clone()) as BoxTransport)
                .ok_or(TransportError::Disconnected)
        }
    }

    fn cand(pid: u16, product: &str) -> Candidate {
        Candidate {
            vid: DeviceFingerprint::VID,
            pid,
            product: product.into(),
            path: format!("path-{pid:04x}"),
        }
    }

    fn setup() -> (FakeSource, Shared, IoThread, mpsc::Receiver<DeviceEvent>) {
        let board = Shared(Arc::new(Mutex::new(MockKeyboard::default())));
        let src = FakeSource {
            plugged: Arc::new(Mutex::new(vec![])),
        };
        let (etx, erx) = mpsc::channel();
        let etx = Mutex::new(etx);
        let io = IoThread::spawn_with(
            src.clone(),
            move |e| {
                let _ = etx.lock().unwrap().send(e);
            },
            true,
            Duration::from_millis(10),
            Duration::from_millis(30),
        );
        (src, board, io, erx)
    }

    fn next(rx: &mpsc::Receiver<DeviceEvent>) -> DeviceEvent {
        rx.recv_timeout(Duration::from_secs(5)).expect("event")
    }

    #[test]
    fn connects_reads_and_disconnects() {
        let (src, board, io, rx) = setup();
        src.plugged.lock().unwrap().push((
            cand(DeviceFingerprint::PID_WIRED, "Rainy 75"),
            board.clone(),
        ));
        assert_eq!(next(&rx), DeviceEvent::Status(ConnectionStatus::Connecting));
        assert!(matches!(
            next(&rx),
            DeviceEvent::Status(ConnectionStatus::Wired(_))
        ));
        let DeviceEvent::Snapshot(snap) = next(&rx) else {
            panic!("expected snapshot")
        };
        assert_eq!(snap.keymap, board.0.lock().unwrap().keymap);

        // Calls run on the I/O thread.
        let v = io
            .call(|ctx| ctx.session().map(|s| s.via.protocol_version()))
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(v, 11);

        // Unplug.
        board.0.lock().unwrap().connected = false;
        src.plugged.lock().unwrap().clear();
        assert_eq!(
            next(&rx),
            DeviceEvent::Status(ConnectionStatus::Disconnected)
        );
        assert!(io.call(|ctx| ctx.session().is_err()).unwrap());
        io.shutdown();
    }

    #[test]
    fn dongle_is_read_only() {
        let (src, board, io, rx) = setup();
        src.plugged.lock().unwrap().push((
            cand(DeviceFingerprint::PID_DONGLE, "Rainy 75 Dongle"),
            board,
        ));
        assert_eq!(next(&rx), DeviceEvent::Status(ConnectionStatus::Connecting));
        let DeviceEvent::Status(s) = next(&rx) else {
            panic!()
        };
        assert!(matches!(s, ConnectionStatus::Dongle(_)));
        assert!(!s.can_write());
        io.shutdown();
    }

    #[test]
    fn other_evision_board_is_unsupported() {
        let (src, board, io, rx) = setup();
        src.plugged
            .lock()
            .unwrap()
            .push((cand(DeviceFingerprint::PID_WIRED, "Some 68"), board));
        assert_eq!(next(&rx), DeviceEvent::Status(ConnectionStatus::Connecting));
        assert!(matches!(
            next(&rx),
            DeviceEvent::Status(ConnectionStatus::Unsupported { .. })
        ));
        io.shutdown();
    }

    #[test]
    fn panic_in_job_drops_device_and_thread_survives() {
        let (src, board, io, rx) = setup();
        src.plugged
            .lock()
            .unwrap()
            .push((cand(DeviceFingerprint::PID_WIRED, "Rainy 75"), board));
        next(&rx);
        next(&rx);
        next(&rx);
        let r: Result<(), RcError> = io.call(|_| panic!("boom"));
        assert!(r.is_err());
        assert_eq!(
            next(&rx),
            DeviceEvent::Status(ConnectionStatus::Disconnected)
        );
        // Still plugged in, so it reconnects on the next poll.
        assert_eq!(next(&rx), DeviceEvent::Status(ConnectionStatus::Connecting));
        io.shutdown();
    }

    #[test]
    fn ranking_prefers_wired() {
        let mut v = [
            Candidate {
                vid: 0x1234,
                pid: 1,
                product: "x".into(),
                path: "a".into(),
            },
            cand(DeviceFingerprint::PID_DONGLE, "d"),
            cand(DeviceFingerprint::PID_WIRED, "w"),
        ];
        v.sort_by_key(|c| c.rank());
        assert_eq!(v[0].pid, DeviceFingerprint::PID_WIRED);
        assert_eq!(v[1].pid, DeviceFingerprint::PID_DONGLE);
    }
}
