//! Removing files: to the Windows Recycle Bin, or (for tests and scripts) to a plain folder.
//! Every file that could not be removed is reported with the reason.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Default)]
pub enum Mode {
    /// Send to the Recycle Bin (restorable from Windows).
    #[default]
    RecycleBin,
    /// Move into this folder instead (used by the end-to-end tests).
    MoveTo(PathBuf),
    /// Like `MoveTo`, but files above the limit are refused, as the Recycle Bin does.
    MoveToLimited(PathBuf, u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Windows refuses it: it does not fit in the Recycle Bin.
    TooLarge,
    /// An open program holds the file.
    InUse,
    Denied,
    Other(String),
}

impl Failure {
    /// Completes the sentence "<file> ..." (Portuguese, shown to the user).
    pub fn explain(&self) -> String {
        match self {
            Failure::TooLarge => "é grande demais para a Lixeira".into(),
            Failure::InUse => "está em uso (feche o programa que o abriu)".into(),
            Failure::Denied => "não pode ser apagado sem permissão de administrador".into(),
            Failure::Other(e) => format!("não pôde ser apagado ({e})"),
        }
    }

    /// Recognizes the error texts of the Windows shell and of the file system.
    pub fn from_message(message: &str) -> Failure {
        let m = message.to_lowercase();
        let has = |needles: &[&str]| needles.iter().any(|n| m.contains(n));
        if has(&["0x80270037", "-2144927689", "too large for the recycle bin"]) {
            Failure::TooLarge
        } else if has(&["0x80070020", "0x80270027", "os error 32", "being used by another process"]) {
            Failure::InUse
        } else if has(&["0x80070005", "0x80270021", "os error 5)", "access is denied"]) {
            Failure::Denied
        } else {
            Failure::Other(message.to_string())
        }
    }
}

#[derive(Debug, Default)]
pub struct Outcome {
    /// Paths that no longer exist at their old location.
    pub removed: HashSet<PathBuf>,
    /// Paths that are still there, and why.
    pub failed: Vec<(PathBuf, Failure)>,
}

pub fn discard(paths: &[PathBuf], mode: &Mode) -> Outcome {
    let mut failed = Vec::new();
    match mode {
        Mode::RecycleBin => {
            // All at once is fast; if anything is refused, retry the rest one by one to know why.
            if trash::delete_all(paths).is_err() {
                for p in paths.iter().filter(|p| p.symlink_metadata().is_ok()) {
                    if let Err(e) = trash::delete(p) {
                        failed.push((p.clone(), diagnose(p, &e.to_string())));
                    }
                }
            }
        }
        Mode::MoveTo(dir) => move_all(paths, dir, u64::MAX, &mut failed),
        Mode::MoveToLimited(dir, max) => move_all(paths, dir, *max, &mut failed),
    }
    outcome(paths, failed)
}

/// Deletes for good (no Recycle Bin). Only call after the user explicitly agreed.
pub fn delete_permanently(paths: &[PathBuf]) -> Outcome {
    let failed = paths
        .iter()
        .filter_map(|p| std::fs::remove_file(p).err().map(|e| (p.clone(), diagnose(p, &e.to_string()))))
        .collect();
    outcome(paths, failed)
}

fn outcome(paths: &[PathBuf], mut failed: Vec<(PathBuf, Failure)>) -> Outcome {
    let still_there: HashSet<&PathBuf> = failed.iter().map(|(p, _)| p).collect();
    let removed = paths.iter().filter(|p| !still_there.contains(p) && p.symlink_metadata().is_err()).cloned().collect();
    failed.sort_by(|a, b| a.0.cmp(&b.0));
    Outcome { removed, failed }
}

/// The shell error is not always specific: check whether another program holds the file.
fn diagnose(path: &Path, message: &str) -> Failure {
    let failure = Failure::from_message(message);
    if failure != Failure::TooLarge && is_locked(path) {
        return Failure::InUse;
    }
    failure
}

fn is_locked(path: &Path) -> bool {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(path)
        .is_err_and(|e| e.raw_os_error() == Some(32))
}

fn move_all(paths: &[PathBuf], dir: &Path, max: u64, failed: &mut Vec<(PathBuf, Failure)>) {
    if let Err(e) = std::fs::create_dir_all(dir) {
        failed.extend(paths.iter().map(|p| (p.clone(), Failure::Other(e.to_string()))));
        return;
    }
    for (i, p) in paths.iter().enumerate() {
        if p.metadata().is_ok_and(|m| m.len() > max) {
            failed.push((p.clone(), Failure::TooLarge));
            continue;
        }
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let target = dir.join(format!("{i:04}_{name}"));
        // copy only when the folder is on another drive: never leave half-removed duplicates behind
        let moved = std::fs::rename(p, &target).or_else(|e| {
            if e.raw_os_error() != Some(17) {
                return Err(e);
            }
            std::fs::copy(p, &target).and_then(|_| std::fs::remove_file(p))
        });
        if let Err(e) = moved {
            failed.push((p.clone(), diagnose(p, &e.to_string())));
        }
    }
}
