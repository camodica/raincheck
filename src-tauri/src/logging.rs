//! Daily log files in `%LOCALAPPDATA%\Raincheck\logs`, kept for 7 days.
//! HID traffic is logged at trace level only when Settings turns it on.

use std::path::Path;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::{fmt, prelude::*, reload, Registry};

pub struct Logging {
    filter: Option<reload::Handle<LevelFilter, Registry>>,
    _guard: Option<tracing_appender::non_blocking::WorkerGuard>,
}

impl Logging {
    pub fn init(dir: &Path, trace: bool) -> Self {
        let (filter, handle) = reload::Layer::new(level(trace));
        let appender = tracing_appender::rolling::Builder::new()
            .rotation(tracing_appender::rolling::Rotation::DAILY)
            .filename_prefix("raincheck")
            .filename_suffix("log")
            .max_log_files(7)
            .build(dir);
        let (guard, ok) = match appender {
            Ok(a) => {
                let (nb, guard) = tracing_appender::non_blocking(a);
                let ok = tracing_subscriber::registry()
                    .with(filter)
                    .with(fmt::layer().with_writer(nb).with_ansi(false))
                    .try_init()
                    .is_ok();
                (Some(guard), ok)
            }
            Err(e) => {
                eprintln!("raincheck: no log file ({e})");
                let ok = tracing_subscriber::registry()
                    .with(filter)
                    .with(fmt::layer())
                    .try_init()
                    .is_ok();
                (None, ok)
            }
        };
        Self {
            filter: ok.then_some(handle),
            _guard: guard,
        }
    }

    pub fn set_trace(&self, trace: bool) {
        if let Some(h) = &self.filter {
            let _ = h.modify(|f| *f = level(trace));
        }
    }
}

fn level(trace: bool) -> LevelFilter {
    if trace {
        LevelFilter::TRACE
    } else {
        LevelFilter::INFO
    }
}
