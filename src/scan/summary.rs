//! Turns a flat list of files into the numbers the UI shows.

use crate::model::{ExtStat, FileEntry, FolderEntry, ScanData};
use std::{collections::HashMap, collections::HashSet, path::Path, path::PathBuf, time::Duration};

/// How many of the heaviest folders are kept.
pub const MAX_FOLDERS: usize = 2000;

/// Builds [`ScanData`] (sorted files, folder totals, extension totals) from raw files.
pub fn summarize(roots: Vec<PathBuf>, mut files: Vec<FileEntry>, dir_count: u64, errors: u64) -> ScanData {
    files.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    let total_size = files.iter().map(|f| f.size).sum();
    let folders = folder_totals(&roots, &files);
    let exts = extension_totals(&files);
    ScanData { roots, files, folders, exts, total_size, dir_count, errors, elapsed: Duration::ZERO }
}

/// The same data after some files were deleted.
pub fn without(data: ScanData, gone: &HashSet<PathBuf>) -> ScanData {
    let files = data.files.into_iter().filter(|f| !gone.contains(&f.path)).collect();
    let mut next = summarize(data.roots, files, data.dir_count, data.errors);
    next.elapsed = data.elapsed;
    next
}

fn folder_totals(roots: &[PathBuf], files: &[FileEntry]) -> Vec<FolderEntry> {
    let mut map: HashMap<&Path, (u64, u64)> = HashMap::new();
    for f in files {
        for ancestor in f.path.ancestors().skip(1) {
            let e = map.entry(ancestor).or_default();
            e.0 += f.size;
            e.1 += 1;
            if roots.iter().any(|r| r == ancestor) {
                break;
            }
        }
    }
    let mut folders: Vec<FolderEntry> = map
        .into_iter()
        .filter(|(p, _)| !roots.iter().any(|r| r == p))
        .map(|(p, (size, files))| FolderEntry { path: p.to_path_buf(), size, files })
        .collect();
    folders.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    folders.truncate(MAX_FOLDERS);
    folders
}

fn extension_totals(files: &[FileEntry]) -> Vec<ExtStat> {
    let mut map: HashMap<String, (u64, u64)> = HashMap::new();
    for f in files {
        let ext = f.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let e = map.entry(ext).or_default();
        e.0 += f.size;
        e.1 += 1;
    }
    let mut exts: Vec<ExtStat> =
        map.into_iter().map(|(ext, (size, count))| ExtStat { ext, size, count }).collect();
    exts.sort_unstable_by(|a, b| b.size.cmp(&a.size).then_with(|| a.ext.cmp(&b.ext)));
    exts
}
