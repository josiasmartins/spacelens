//! The scan engine: walk the disk, summarize, find duplicates.

mod dupes;
mod summary;
mod walk;

pub use dupes::{candidates, find as find_duplicates, resolve as resolve_duplicates};
pub use summary::{summarize, without};

use crate::model::{Msg, Progress, ScanData};
use std::{
    path::PathBuf,
    sync::{atomic::Ordering::Relaxed, mpsc::Sender, Arc},
    time::Instant,
};

/// Walks `roots` and returns the summary, or `None` if the scan was cancelled.
pub fn scan(roots: &[PathBuf], prog: &Arc<Progress>) -> Option<ScanData> {
    let start = Instant::now();
    let (files, dirs, errors) = walk::walk(roots, prog);
    if prog.cancel.load(Relaxed) {
        return None;
    }
    let mut data = summarize(roots.to_vec(), files, dirs, errors);
    data.elapsed = start.elapsed();
    Some(data)
}

/// Full job for the UI thread-pool: scan, publish the summary at once, then look for duplicates
/// in the background and publish them too. `notify` wakes the UI after every message.
pub fn run(roots: Vec<PathBuf>, min_dup: u64, prog: Arc<Progress>, tx: Sender<Msg>, notify: impl Fn()) {
    let Some(data) = scan(&roots, &prog) else {
        let _ = tx.send(Msg::Cancelled);
        return notify();
    };
    let candidates = candidates(&data.files, min_dup);
    let _ = tx.send(Msg::Scanned(Box::new(data)));
    notify();

    let groups = resolve_duplicates(candidates, &prog);
    let _ = tx.send(if prog.cancel.load(Relaxed) { Msg::Cancelled } else { Msg::Dupes(groups) });
    notify();
}
