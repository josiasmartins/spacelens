//! Plain data types shared by the scan engine and the user interface.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, AtomicU64},
    time::{Duration, SystemTime},
};

/// Live counters the UI reads while a scan runs on another thread.
#[derive(Default)]
pub struct Progress {
    /// Files found so far.
    pub files: AtomicU64,
    /// Total bytes of the files found so far.
    pub bytes: AtomicU64,
    /// Files hashed so far (duplicate detection).
    pub hash_done: AtomicU64,
    /// Files that still have to be hashed in total.
    pub hash_total: AtomicU64,
    /// Set to `true` to stop the scan as soon as possible.
    pub cancel: AtomicBool,
}

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// A folder with the cumulative size of everything below it.
#[derive(Clone, Debug)]
pub struct FolderEntry {
    pub path: PathBuf,
    pub size: u64,
    pub files: u64,
}

/// Total size per file extension (lower case, empty = no extension).
#[derive(Clone, Debug)]
pub struct ExtStat {
    pub ext: String,
    pub size: u64,
    pub count: u64,
}

/// Files with exactly the same content. `files[0]` is the oldest copy.
#[derive(Clone, Debug)]
pub struct DupGroup {
    pub size: u64,
    pub files: Vec<FileEntry>,
}

impl DupGroup {
    /// Bytes that could be freed by keeping a single copy.
    pub fn wasted(&self) -> u64 {
        self.size * (self.files.len() as u64).saturating_sub(1)
    }
}

#[derive(Default, Debug)]
pub struct ScanData {
    pub roots: Vec<PathBuf>,
    /// Sorted from the largest to the smallest.
    pub files: Vec<FileEntry>,
    /// The 2000 heaviest folders, largest first (the roots themselves are left out).
    pub folders: Vec<FolderEntry>,
    /// Sorted by total size, largest first.
    pub exts: Vec<ExtStat>,
    pub total_size: u64,
    pub dir_count: u64,
    /// Entries that could not be read (permissions, files in use...).
    pub errors: u64,
    pub elapsed: Duration,
}

/// Messages the scan thread sends to the UI.
pub enum Msg {
    Scanned(Box<ScanData>),
    Dupes(Vec<DupGroup>),
    Cancelled,
}
