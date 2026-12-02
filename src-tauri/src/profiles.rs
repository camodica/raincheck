//! Profiles in `Documents\Raincheck`, backups in its `Backups` folder, and
//! the built-in "Wobkey default".

use crate::store::{self, io_err, Paths};
use raincheck_core::profile::{self, Profile, ProfileMeta};
use raincheck_core::{layout, ChangeQueue, Macro, RcError, RcResult, Snapshot, LAYERS};
use std::path::{Path, PathBuf};

pub const BUILTIN_NAME: &str = "Wobkey default";

fn suffix() -> String {
    format!(".{}", profile::EXTENSION)
}

/// Make a profile name safe as a Windows file name.
pub fn file_name(name: &str) -> RcResult<String> {
    let clean: String = name
        .trim()
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let clean = clean.trim_end_matches(['.', ' ']).to_string();
    if clean.is_empty() {
        return Err(RcError::Profile("Give the profile a name.".into()));
    }
    Ok(format!("{clean}{}", suffix()))
}

fn path_for(paths: &Paths, name: &str) -> RcResult<PathBuf> {
    if name == BUILTIN_NAME {
        return Ok(paths.builtin_default());
    }
    Ok(paths.profiles.join(file_name(name)?))
}

pub fn parse(s: &str) -> RcResult<Profile> {
    profile::from_json(s).map_err(|e| RcError::Profile(e.to_string()))
}

pub fn read(path: &Path) -> RcResult<Profile> {
    let s = std::fs::read_to_string(path).map_err(io_err)?;
    parse(&s)
}

pub fn from_snapshot(name: &str, snap: &Snapshot) -> Profile {
    Profile {
        format: profile::FORMAT,
        name: name.to_string(),
        device: snap.fingerprint.clone(),
        saved: store::rfc3339_now(),
        keymap: snap.keymap.clone(),
        macros: snap.macros.clone(),
    }
}

fn same_macros(a: &[Macro], b: &[Macro]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.steps == y.steps)
}

/// The profile's physical keys and macros equal the board's.
pub fn matches(p: &Profile, snap: &Snapshot) -> bool {
    (0..LAYERS).all(|l| {
        layout::KEYS
            .iter()
            .all(|k| p.keymap.get_key(l, k.id) == snap.keymap.get_key(l, k.id))
    }) && same_macros(&p.macros, &snap.macros)
}

fn meta(p: &Profile, builtin: bool, live: Option<&Snapshot>) -> ProfileMeta {
    ProfileMeta {
        name: p.name.clone(),
        saved: p.saved.clone(),
        macro_count: p.macros.iter().filter(|m| !m.steps.is_empty()).count(),
        builtin,
        live: live.is_some_and(|s| matches(p, s)),
    }
}

/// Built-in first, then saved profiles by name. Unreadable files are
/// skipped (and logged).
pub fn list(paths: &Paths, live: Option<&Snapshot>) -> Vec<ProfileMeta> {
    let mut out = Vec::new();
    if let Ok(p) = read(&paths.builtin_default()) {
        let mut p = p;
        p.name = BUILTIN_NAME.into();
        out.push(meta(&p, true, live));
    }
    let mut saved = Vec::new();
    if let Ok(dir) = std::fs::read_dir(&paths.profiles) {
        for e in dir.flatten() {
            let path = e.path();
            let is_profile = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(&suffix()));
            if !is_profile || !path.is_file() {
                continue;
            }
            match read(&path) {
                Ok(p) => saved.push(meta(&p, false, live)),
                Err(e) => tracing::warn!("skipping {}: {e}", path.display()),
            }
        }
    }
    saved.sort_by_key(|m| m.name.to_lowercase());
    out.extend(saved);
    out
}

pub fn save(paths: &Paths, name: &str, snap: &Snapshot) -> RcResult<ProfileMeta> {
    if name.trim() == BUILTIN_NAME {
        return Err(RcError::Profile(format!(
            "\"{BUILTIN_NAME}\" is built in. Pick another name."
        )));
    }
    let p = from_snapshot(name.trim(), snap);
    store::write_atomic(
        &path_for(paths, name.trim())?,
        profile::to_json(&p).as_bytes(),
    )?;
    Ok(meta(&p, false, None))
}

pub fn load(paths: &Paths, name: &str) -> RcResult<Profile> {
    let path = path_for(paths, name)?;
    if !path.exists() {
        return Err(RcError::Profile(format!(
            "There's no profile called \"{name}\"."
        )));
    }
    read(&path)
}

pub fn delete(paths: &Paths, name: &str) -> RcResult<()> {
    if name == BUILTIN_NAME {
        return Err(RcError::Profile(format!(
            "\"{BUILTIN_NAME}\" can't be deleted."
        )));
    }
    std::fs::remove_file(path_for(paths, name)?).map_err(io_err)
}

/// Copy a validated profile into the profiles folder, renaming it if the
/// name is taken.
pub fn import(paths: &Paths, from: &Path) -> RcResult<ProfileMeta> {
    let mut p = read(from)?;
    let base = if p.name.trim().is_empty() || p.name == BUILTIN_NAME {
        from.file_name()
            .and_then(|n| n.to_str())
            .map(|n| {
                n.trim_end_matches(&suffix())
                    .trim_end_matches(".json")
                    .to_string()
            })
            .unwrap_or_else(|| "Imported".into())
    } else {
        p.name.trim().to_string()
    };
    let mut name = base.clone();
    let mut n = 2;
    while path_for(paths, &name)?.exists() {
        name = format!("{base} ({n})");
        n += 1;
    }
    p.name = name.clone();
    store::write_atomic(&path_for(paths, &name)?, profile::to_json(&p).as_bytes())?;
    Ok(meta(&p, false, None))
}

pub fn export(paths: &Paths, name: &str, to: &Path) -> RcResult<()> {
    let p = load(paths, name)?;
    store::write_atomic(to, profile::to_json(&p).as_bytes())
}

/// Write `Backups\Backup <date>.rainy75.json` from a fresh read.
pub fn write_backup(paths: &Paths, snap: &Snapshot) -> RcResult<String> {
    let name = format!("Backup {}", store::file_stamp());
    let p = from_snapshot(&name, snap);
    let path = paths.backups.join(file_name(&name)?);
    store::write_atomic(&path, profile::to_json(&p).as_bytes())?;
    Ok(path.to_string_lossy().into_owned())
}

/// Capture the board's first-ever read as the built-in default.
pub fn capture_builtin(paths: &Paths, snap: &Snapshot) {
    let path = paths.builtin_default();
    if path.exists() {
        return;
    }
    let p = from_snapshot(BUILTIN_NAME, snap);
    match store::write_atomic(&path, profile::to_json(&p).as_bytes()) {
        Ok(()) => tracing::info!("captured the Wobkey default profile"),
        Err(e) => tracing::warn!("couldn't capture the Wobkey default: {e}"),
    }
}

/// Queue the changes that turn the current working state into `p`.
pub fn queue_profile(q: &mut ChangeQueue, p: &Profile) {
    // Each key is set at most once, so one working view is enough.
    let Some(working) = q.working().or_else(|| q.base.clone()) else {
        return;
    };
    for l in 0..LAYERS {
        for k in layout::KEYS.iter() {
            let Some(to) = p.keymap.get_key(l, k.id) else {
                continue;
            };
            if to.is_dangerous() {
                continue;
            }
            if working.keymap.get_key(l, k.id) != Some(to) {
                q.set_key(l as u8, k.id, to);
            }
        }
    }
    if !same_macros(&working.macros, &p.macros) {
        q.set_macros(p.macros.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("Work: day").unwrap(), "Work_ day.rainy75.json");
        assert!(file_name("  ").is_err());
        assert_eq!(file_name("a.").unwrap(), "a.rainy75.json");
    }
}
