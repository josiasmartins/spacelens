//! Parallel directory walker.
//!
//! On Windows `read_dir` already returns size and date together with the name, so no per-file
//! `stat` is needed. Every sub-folder becomes a task in a dedicated thread pool.

use crate::model::{FileEntry, Progress};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Arc, Mutex,
    },
};

struct Ctx {
    out: Mutex<Vec<Vec<FileEntry>>>,
    dirs: AtomicU64,
    errors: AtomicU64,
    prog: Arc<Progress>,
}

/// Number of worker threads for I/O heavy work (more than cores: threads wait on the disk).
pub(crate) fn io_threads() -> usize {
    (std::thread::available_parallelism().map_or(4, |n| n.get()) * 2).max(8)
}

/// Walks every root. Symlinks and junctions are skipped (no loops, no double counting).
/// Returns `(files, folders visited, unreadable entries)`.
pub fn walk(roots: &[PathBuf], prog: &Arc<Progress>) -> (Vec<FileEntry>, u64, u64) {
    let ctx = Ctx {
        out: Mutex::new(Vec::new()),
        dirs: AtomicU64::new(0),
        errors: AtomicU64::new(0),
        prog: prog.clone(),
    };
    match rayon::ThreadPoolBuilder::new().num_threads(io_threads()).build() {
        Ok(pool) => pool.scope(|s| {
            for root in roots {
                let (root, c) = (root.clone(), &ctx);
                s.spawn(move |s| visit(s, root, c));
            }
        }),
        Err(_) => rayon::scope(|s| {
            for root in roots {
                let (root, c) = (root.clone(), &ctx);
                s.spawn(move |s| visit(s, root, c));
            }
        }),
    }
    let chunks = ctx.out.into_inner().unwrap_or_default();
    let mut files = Vec::with_capacity(chunks.iter().map(Vec::len).sum());
    for chunk in chunks {
        files.extend(chunk);
    }
    (files, ctx.dirs.load(Relaxed), ctx.errors.load(Relaxed))
}

fn visit<'s>(s: &rayon::Scope<'s>, dir: PathBuf, c: &'s Ctx) {
    if c.prog.cancel.load(Relaxed) {
        return;
    }
    c.dirs.fetch_add(1, Relaxed);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        c.errors.fetch_add(1, Relaxed);
        return;
    };
    let mut local = Vec::new();
    let mut bytes = 0u64;
    for entry in entries {
        let Ok(entry) = entry else {
            c.errors.fetch_add(1, Relaxed);
            continue;
        };
        let Ok(kind) = entry.file_type() else {
            c.errors.fetch_add(1, Relaxed);
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            let sub = entry.path();
            s.spawn(move |s| visit(s, sub, c));
        } else if kind.is_file() {
            match entry.metadata() {
                Ok(m) => {
                    bytes += m.len();
                    local.push(FileEntry { path: entry.path(), size: m.len(), modified: m.modified().ok() });
                }
                Err(_) => {
                    c.errors.fetch_add(1, Relaxed);
                }
            }
        }
    }
    if !local.is_empty() {
        c.prog.files.fetch_add(local.len() as u64, Relaxed);
        c.prog.bytes.fetch_add(bytes, Relaxed);
        c.out.lock().unwrap_or_else(|e| e.into_inner()).push(local);
    }
}
