//! The scan engine: counting files, folder totals, extensions, multiple roots, cancel.
mod common;
use common::*;
use spacelens::{scan, Progress};
use std::sync::{atomic::Ordering::Relaxed, Arc};

fn scan_fixture(f: &Fixture) -> spacelens::ScanData {
    scan::scan(std::slice::from_ref(&f.root), &Arc::new(Progress::default())).expect("not cancelled")
}

#[test]
fn counts_files_folders_and_bytes() {
    let f = Fixture::standard("scan-counts");
    let d = scan_fixture(&f);
    assert_eq!(d.files.len(), FILES);
    assert_eq!(d.total_size, TOTAL);
    assert_eq!(d.dir_count as usize, DIRS);
    assert_eq!(d.errors, 0);
    assert_eq!(d.roots, vec![f.root.clone()]);
}

#[test]
fn files_come_sorted_from_largest_to_smallest() {
    let d = scan_fixture(&Fixture::standard("scan-sorted"));
    assert!(d.files.windows(2).all(|w| w[0].size >= w[1].size));
    assert_eq!(d.files[0].size, 3_000_000);
    assert_eq!(d.files.last().unwrap().size, 0, "the empty file is counted and comes last");
}

#[test]
fn records_the_modification_date() {
    let f = Fixture::standard("scan-dates");
    let d = scan_fixture(&f);
    let ancient = d.files.iter().find(|x| x.path.ends_with("ancient.txt")).unwrap();
    let age = std::time::SystemTime::now().duration_since(ancient.modified.unwrap()).unwrap().as_secs();
    assert!((8 * YEAR - 60..8 * YEAR + 60).contains(&age), "age was {age}");
}

#[test]
fn folder_totals_include_everything_below() {
    let f = Fixture::standard("scan-folders");
    let d = scan_fixture(&f);
    let by = |rel: &str| d.folders.iter().find(|x| x.path == f.path(rel)).unwrap_or_else(|| panic!("{rel} missing"));
    assert_eq!((by("videos").size, by("videos").files), (6_000_000, 2));
    assert_eq!((by("docs").size, by("docs").files), (200_000 * 2 + 10_000 * 2 + 300, 5));
    assert_eq!((by("nested").size, by("nested").files), (100_000, 1), "deep files count for every parent");
    assert_eq!(by("nested/a/b/c").size, 100_000);
    assert_eq!(d.folders.len(), DIRS - 1, "the root itself is not listed");
    assert!(d.folders.iter().all(|x| x.path != f.root));
    assert_eq!(d.folders[0].path, f.path("videos"), "heaviest folder first");
    assert!(d.folders.windows(2).all(|w| w[0].size >= w[1].size));
}

#[test]
fn extension_totals_are_case_insensitive_and_sorted() {
    let f = Fixture::standard("scan-exts");
    write(&f.path("SHOUT.MP4"), &bytes(50, 1000), DAY);
    let d = scan_fixture(&f);
    let ext = |e: &str| d.exts.iter().find(|x| x.ext == e).unwrap_or_else(|| panic!("no .{e}"));
    assert_eq!((ext("mp4").size, ext("mp4").count), (6_001_000, 3), ".MP4 and .mp4 are the same");
    assert_eq!(ext("txt").count, 5);
    assert_eq!(ext("").count, 1, "LICENSE has no extension");
    assert_eq!(d.exts[0].ext, "mp4");
    assert!(d.exts.windows(2).all(|w| w[0].size >= w[1].size));
}

#[test]
fn several_roots_are_summed_and_listed_separately() {
    let a = Fixture::standard("scan-multi-a");
    let b = Fixture::empty("scan-multi-b");
    write(&b.path("x/one.bin"), &bytes(70, 4_000), DAY);
    let d = scan::scan(&[a.root.clone(), b.root.clone()], &Arc::new(Progress::default())).unwrap();
    assert_eq!(d.files.len(), FILES + 1);
    assert_eq!(d.total_size, TOTAL + 4_000);
    assert!(d.folders.iter().any(|x| x.path == b.path("x") && x.size == 4_000));
    assert!(d.folders.iter().all(|x| x.path != a.root && x.path != b.root));
}

#[test]
fn a_missing_folder_is_an_error_not_a_crash() {
    let f = Fixture::empty("scan-missing");
    let d = scan::scan(&[f.path("nope")], &Arc::new(Progress::default())).unwrap();
    assert_eq!((d.files.len(), d.errors), (0, 1));
}

#[test]
fn an_empty_folder_scans_to_nothing() {
    let d = scan_fixture(&Fixture::empty("scan-empty"));
    assert_eq!((d.files.len(), d.total_size, d.folders.len(), d.exts.len()), (0, 0, 0, 0));
}

#[test]
fn progress_counters_match_the_result() {
    let f = Fixture::standard("scan-progress");
    let prog = Arc::new(Progress::default());
    let d = scan::scan(std::slice::from_ref(&f.root), &prog).unwrap();
    assert_eq!(prog.files.load(Relaxed) as usize, d.files.len());
    assert_eq!(prog.bytes.load(Relaxed), d.total_size);
}

#[test]
fn a_cancelled_scan_returns_nothing() {
    let f = Fixture::standard("scan-cancel");
    let prog = Arc::new(Progress::default());
    prog.cancel.store(true, Relaxed);
    assert!(scan::scan(std::slice::from_ref(&f.root), &prog).is_none());
}

#[test]
fn unicode_and_spaces_in_names_work() {
    let f = Fixture::empty("scan-unicode");
    write(&f.path("pasta com espaço/vídeo único (1).mp4"), &bytes(71, 2_000), DAY);
    let d = scan_fixture(&f);
    assert_eq!(d.files.len(), 1);
    assert!(d.files[0].path.ends_with("vídeo único (1).mp4"));
}

#[test]
fn symlinks_are_not_followed() {
    let f = Fixture::standard("scan-links");
    // Creating symlinks needs a privilege on Windows: when it is missing there is nothing to test.
    if std::os::windows::fs::symlink_dir(f.path("videos"), f.path("link-to-videos")).is_err() {
        return;
    }
    let d = scan_fixture(&f);
    assert_eq!(d.files.len(), FILES, "the link must not double count its target");
    assert_eq!(d.total_size, TOTAL);
}

#[test]
fn removing_files_updates_every_total() {
    let f = Fixture::standard("scan-without");
    let d = scan_fixture(&f);
    let gone = [f.path("videos/movie_copy.mp4"), f.path("docs/notes.txt")].into_iter().collect();
    let d = scan::without(d, &gone);
    assert_eq!(d.files.len(), FILES - 2);
    assert_eq!(d.total_size, TOTAL - 3_000_000 - 10_000);
    let videos = d.folders.iter().find(|x| x.path == f.path("videos")).unwrap();
    assert_eq!((videos.size, videos.files), (3_000_000, 1));
    assert_eq!(d.exts.iter().find(|x| x.ext == "mp4").unwrap().count, 1);
    assert_eq!(d.dir_count as usize, DIRS, "folder count is kept");
}
