//! "Save diagnostics to a file": a zip with the logs, versions, device
//! details and the current snapshot. Macro contents are redacted unless
//! the person ticks the box.

use crate::store::{self, io_err, Paths};
use raincheck_core::{ChangeQueue, Macro, MacroStep, PendingChange, RcResult, Settings, Snapshot};
use serde::Serialize;
use std::io::Write;
use std::path::PathBuf;

/// What the I/O thread knows about the open device.
#[derive(Clone, Debug, Default, Serialize)]
pub struct DeviceInfo {
    pub product: Option<String>,
    pub path: Option<String>,
    pub calibration_moved: Vec<(String, usize, usize)>,
    pub calibration_unmatched: Vec<String>,
    pub macro_write_interrupted: bool,
    pub macro_decode_error: Option<String>,
}

#[derive(Serialize)]
struct Info<'a> {
    app_version: &'a str,
    os: &'a str,
    arch: &'a str,
    os_version: String,
    created: String,
    status: &'a raincheck_core::ConnectionStatus,
    device: &'a DeviceInfo,
    settings: &'a Settings,
    macros_included: bool,
}

fn redact_macros(ms: &mut [Macro]) {
    for m in ms {
        let n = m.steps.len();
        m.name = if m.name.is_empty() {
            String::new()
        } else {
            "[redacted]".into()
        };
        m.steps = if n == 0 {
            vec![]
        } else {
            vec![MacroStep::Text(format!("[{n} steps redacted]"))]
        };
    }
}

fn os_version() -> String {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/C", "ver"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    }
    #[cfg(not(windows))]
    {
        String::new()
    }
}

#[allow(clippy::too_many_arguments)]
pub fn save(
    paths: &Paths,
    status: &raincheck_core::ConnectionStatus,
    device: &DeviceInfo,
    snapshot: Option<Snapshot>,
    queue: &ChangeQueue,
    settings: &Settings,
    include_macros: bool,
) -> RcResult<String> {
    let mut snapshot = snapshot;
    let mut queue = queue.clone();
    if !include_macros {
        if let Some(s) = snapshot.as_mut() {
            redact_macros(&mut s.macros);
        }
        if let Some(b) = queue.base.as_mut() {
            redact_macros(&mut b.macros);
        }
        for c in &mut queue.changes {
            if let PendingChange::SetMacros { from, to } = &mut c.change {
                redact_macros(from);
                redact_macros(to);
            }
        }
    }
    let info = Info {
        app_version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        arch: std::env::consts::ARCH,
        os_version: os_version(),
        created: store::rfc3339_now(),
        status,
        device,
        settings,
        macros_included: include_macros,
    };

    let out: PathBuf = paths
        .profiles
        .join(format!("Raincheck diagnostics {}.zip", store::file_stamp()));
    std::fs::create_dir_all(&paths.profiles).map_err(io_err)?;
    let file = std::fs::File::create(&out).map_err(io_err)?;
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut add = |name: &str, bytes: &[u8]| -> RcResult<()> {
        zip.start_file(name, opts).map_err(io_err)?;
        zip.write_all(bytes).map_err(io_err)
    };
    add(
        "info.json",
        &serde_json::to_vec_pretty(&info).map_err(io_err)?,
    )?;
    add(
        "snapshot.json",
        &serde_json::to_vec_pretty(&snapshot).map_err(io_err)?,
    )?;
    add(
        "pending.json",
        &serde_json::to_vec_pretty(&queue).map_err(io_err)?,
    )?;
    if let Ok(dir) = std::fs::read_dir(&paths.logs) {
        for e in dir.flatten() {
            let p = e.path();
            if p.is_file() {
                if let (Some(name), Ok(bytes)) =
                    (p.file_name().and_then(|n| n.to_str()), std::fs::read(&p))
                {
                    add(&format!("logs/{name}"), &bytes)?;
                }
            }
        }
    }
    zip.finish().map_err(io_err)?;
    Ok(out.to_string_lossy().into_owned())
}
