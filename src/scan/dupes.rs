//! Duplicate detection in three cheap-to-expensive stages (all hashing is BLAKE3):
//!
//! 1. same size → hash of the first 64 KB
//! 2. (files > 1 MB) hash of a 64 KB sample from the middle and one from the end
//! 3. hash of the whole file, only for what still looks identical

use super::walk::io_threads;
use crate::model::{DupGroup, FileEntry, Progress};
use rayon::prelude::*;
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::atomic::Ordering::Relaxed,
};

const HEAD: u64 = 64 * 1024;
const LARGE: u64 = 1 << 20;

/// Finds groups of identical files among `files` that are at least `min_size` bytes.
/// Biggest waste first; inside a group the oldest copy comes first.
pub fn find(files: &[FileEntry], min_size: u64, prog: &Progress) -> Vec<DupGroup> {
    resolve(candidates(files, min_size), prog)
}

/// Runs the hashing stages over groups of same-size files (see [`candidates`]).
pub fn resolve(groups: Vec<Vec<FileEntry>>, prog: &Progress) -> Vec<DupGroup> {
    match rayon::ThreadPoolBuilder::new().num_threads(io_threads()).build() {
        Ok(pool) => pool.install(|| refine(groups, prog)),
        Err(_) => refine(groups, prog),
    }
}

/// Groups files that have exactly the same size (and at least `min_size` bytes).
pub fn candidates(files: &[FileEntry], min_size: u64) -> Vec<Vec<FileEntry>> {
    let mut by_size: HashMap<u64, Vec<&FileEntry>> = HashMap::new();
    for f in files.iter().filter(|f| f.size >= min_size.max(1)) {
        by_size.entry(f.size).or_default().push(f);
    }
    by_size
        .into_values()
        .filter(|v| v.len() > 1)
        .map(|v| v.into_iter().cloned().collect())
        .collect()
}

fn refine(candidates: Vec<Vec<FileEntry>>, prog: &Progress) -> Vec<DupGroup> {
    prog.hash_total.store(count(&candidates), Relaxed);
    prog.hash_done.store(0, Relaxed);

    let stage1 = split_by_hash(candidates, prog, |f| hash_prefix(&f.path, HEAD));
    // files up to 64 KB were already read completely
    let (done, big): (Vec<_>, Vec<_>) = stage1.into_iter().partition(|g| g[0].size <= HEAD);

    let (large, medium): (Vec<_>, Vec<_>) = big.into_iter().partition(|g| g[0].size > LARGE);
    prog.hash_total.fetch_add(count(&large), Relaxed);
    let large = split_by_hash(large, prog, |f| hash_samples(&f.path, f.size));
    let rest: Vec<_> = medium.into_iter().chain(large).collect();

    prog.hash_total.fetch_add(count(&rest), Relaxed);
    let stage3 = split_by_hash(rest, prog, |f| hash_prefix(&f.path, u64::MAX));

    let mut out: Vec<DupGroup> = done
        .into_iter()
        .chain(stage3)
        .map(|mut files| {
            files.sort_by_key(|f| f.modified); // oldest first
            DupGroup { size: files[0].size, files }
        })
        .collect();
    out.sort_unstable_by(|a, b| b.wasted().cmp(&a.wasted()).then_with(|| a.files[0].path.cmp(&b.files[0].path)));
    out
}

fn count(groups: &[Vec<FileEntry>]) -> u64 {
    groups.iter().map(|g| g.len() as u64).sum()
}

/// Re-groups every file by `hash` (all files in parallel); keeps groups with more than one file.
fn split_by_hash(
    groups: Vec<Vec<FileEntry>>,
    prog: &Progress,
    hash: impl Fn(&FileEntry) -> Option<blake3::Hash> + Sync,
) -> Vec<Vec<FileEntry>> {
    let flat: Vec<(usize, FileEntry)> = groups
        .into_iter()
        .enumerate()
        .flat_map(|(i, g)| g.into_iter().map(move |f| (i, f)))
        .collect();
    let hashed: Vec<_> = flat
        .into_par_iter()
        .map(|(i, f)| {
            let h = if prog.cancel.load(Relaxed) { None } else { hash(&f) };
            prog.hash_done.fetch_add(1, Relaxed);
            (i, h, f)
        })
        .collect();
    let mut map: HashMap<(usize, blake3::Hash), Vec<FileEntry>> = HashMap::new();
    for (i, h, f) in hashed {
        if let Some(h) = h {
            map.entry((i, h)).or_default().push(f);
        }
    }
    map.into_values().filter(|v| v.len() > 1).collect()
}

/// Hash of the first `limit` bytes (`u64::MAX` = the whole file). `None` if unreadable.
fn hash_prefix(path: &Path, limit: u64) -> Option<blake3::Hash> {
    let mut file = File::open(path).ok()?.take(limit);
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            return Some(hasher.finalize());
        }
        hasher.update(&buf[..n]);
    }
}

/// Hash of one sample from the middle and one from the end of the file.
fn hash_samples(path: &Path, size: u64) -> Option<blake3::Hash> {
    let mut file = File::open(path).ok()?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; HEAD as usize];
    for offset in [size / 2, size.saturating_sub(HEAD)] {
        file.seek(SeekFrom::Start(offset)).ok()?;
        let n = file.read(&mut buf).ok()?;
        hasher.update(&buf[..n]);
    }
    Some(hasher.finalize())
}
