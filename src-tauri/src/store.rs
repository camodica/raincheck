//! Files on disk: folders, atomic writes, pending.json and settings.json.

use raincheck_core::{ChangeQueue, RcError, RcResult, Settings};
use serde::{de::DeserializeOwned, Serialize};
use std::path::{Path, PathBuf};

/// Every folder the backend uses.
#[derive(Clone, Debug)]
pub struct Paths {
    /// `%APPDATA%\Raincheck`: pending.json, settings.json, the captured
    /// Wobkey default.
    pub data: PathBuf,
    /// `%LOCALAPPDATA%\Raincheck\logs`.
    pub logs: PathBuf,
    /// `Documents\Raincheck`: profiles.
    pub profiles: PathBuf,
    /// `Documents\Raincheck\Backups`.
    pub backups: PathBuf,
}

impl Paths {
    pub fn new(data_root: PathBuf, local_root: PathBuf, documents: PathBuf) -> Self {
        let profiles = documents.join("Raincheck");
        Self {
            data: data_root.join("Raincheck"),
            logs: local_root.join("Raincheck").join("logs"),
            backups: profiles.join("Backups"),
            profiles,
        }
    }

    pub fn pending(&self) -> PathBuf {
        self.data.join("pending.json")
    }

    pub fn settings(&self) -> PathBuf {
        self.data.join("settings.json")
    }

    /// The "Wobkey default" profile captured at first connect.
    pub fn builtin_default(&self) -> PathBuf {
        self.data.join("wobkey-default.rainy75.json")
    }

    pub fn ensure(&self) {
        for d in [&self.data, &self.logs, &self.profiles, &self.backups] {
            if let Err(e) = std::fs::create_dir_all(d) {
                tracing::warn!("couldn't create {}: {e}", d.display());
            }
        }
    }
}

pub fn io_err(e: impl std::fmt::Display) -> RcError {
    RcError::Io(e.to_string())
}

/// Write via a temp file in the same folder, then rename over the target,
/// so a crash never leaves a half-written file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> RcResult<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(io_err)?;
    }
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|e| e.to_str()).unwrap_or("")
    ));
    std::fs::write(&tmp, bytes).map_err(io_err)?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io_err(e)
    })
}

pub fn save_json<T: Serialize>(path: &Path, v: &T) -> RcResult<()> {
    let s = serde_json::to_vec_pretty(v).map_err(io_err)?;
    write_atomic(path, &s)
}

/// Read JSON, or `None` if the file is missing. A corrupt file is moved
/// aside to `<name>.bad` so it can be inspected and doesn't block startup.
pub fn load_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let s = std::fs::read(path).ok()?;
    match serde_json::from_slice(&s) {
        Ok(v) => Some(v),
        Err(e) => {
            tracing::warn!("{} is unreadable ({e}); moving it aside", path.display());
            let _ = std::fs::rename(path, path.with_extension("bad"));
            None
        }
    }
}

pub fn load_queue(p: &Paths) -> ChangeQueue {
    load_json(&p.pending()).unwrap_or_default()
}

pub fn save_queue(p: &Paths, q: &ChangeQueue) {
    if let Err(e) = save_json(&p.pending(), q) {
        tracing::error!("couldn't save pending.json: {e}");
    }
}

pub fn load_settings(p: &Paths) -> Settings {
    load_json(&p.settings()).unwrap_or_default()
}

/// UTC time pieces from the system clock: (year, month, day, h, m, s).
pub fn utc_now() -> (i64, u32, u32, u32, u32, u32) {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        y,
        m,
        d,
        (rem / 3600) as u32,
        (rem % 3600 / 60) as u32,
        (rem % 60) as u32,
    )
}

/// RFC 3339 UTC timestamp, e.g. `2026-12-02T09:31:14Z`.
pub fn rfc3339_now() -> String {
    let (y, mo, d, h, mi, s) = utc_now();
    format!("{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

/// File-name-safe stamp, e.g. `2026-12-02 09-31-14`.
pub fn file_stamp() -> String {
    let (y, mo, d, h, mi, s) = utc_now();
    format!("{y:04}-{mo:02}-{d:02} {h:02}-{mi:02}-{s:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_replaces() {
        let dir = std::env::temp_dir().join(format!("rc-store-{}", std::process::id()));
        let f = dir.join("pending.json");
        write_atomic(&f, b"one").unwrap();
        write_atomic(&f, b"two").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"two");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn timestamp_shape() {
        let t = rfc3339_now();
        assert_eq!(t.len(), 20);
        assert!(t.ends_with('Z'));
        assert!(t.as_str() > "2026-01-01");
    }
}
