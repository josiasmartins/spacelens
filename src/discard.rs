//! Removing files: to the Windows Recycle Bin, or (for tests and scripts) to a plain folder.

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
}

#[derive(Debug, Default)]
pub struct Outcome {
    /// Paths that no longer exist at their old location.
    pub removed: HashSet<PathBuf>,
    /// First error, if anything failed.
    pub error: Option<String>,
}

pub fn discard(paths: &[PathBuf], mode: &Mode) -> Outcome {
    let error = match mode {
        Mode::RecycleBin => trash::delete_all(paths).err().map(|e| e.to_string()),
        Mode::MoveTo(dir) => move_all(paths, dir),
    };
    let removed = paths.iter().filter(|p| !p.exists()).cloned().collect();
    Outcome { removed, error }
}

fn move_all(paths: &[PathBuf], dir: &Path) -> Option<String> {
    if let Err(e) = std::fs::create_dir_all(dir) {
        return Some(e.to_string());
    }
    let mut first_error = None;
    for (i, p) in paths.iter().enumerate() {
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let target = dir.join(format!("{i:04}_{name}"));
        let moved = std::fs::rename(p, &target).or_else(|_| std::fs::copy(p, &target).and_then(|_| std::fs::remove_file(p)));
        if let Err(e) = moved {
            first_error.get_or_insert(format!("{}: {e}", p.display()));
        }
    }
    first_error
}
