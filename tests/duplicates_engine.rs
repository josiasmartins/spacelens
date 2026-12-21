//! Duplicate detection: stages, thresholds, ordering and edge cases.
mod common;
use common::*;
use spacelens::{scan, DupGroup, Progress};
use std::sync::{atomic::Ordering::Relaxed, Arc};

fn dupes(f: &Fixture, min: u64) -> Vec<DupGroup> {
    let prog = Arc::new(Progress::default());
    let data = scan::scan(std::slice::from_ref(&f.root), &prog).unwrap();
    scan::find_duplicates(&data.files, min, &prog)
}

fn names_in(g: &DupGroup) -> Vec<String> {
    g.files.iter().map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned()).collect()
}

#[test]
fn finds_identical_files_sorted_by_wasted_space() {
    let f = Fixture::standard("dup-basic");
    let g = dupes(&f, 1024);
    assert_eq!(g.len(), 3);
    assert_eq!(g.iter().map(DupGroup::wasted).collect::<Vec<_>>(), [3_000_000, 200_000, 10_000]);
    assert_eq!(g.iter().map(DupGroup::wasted).sum::<u64>(), WASTED_1KB);
}

#[test]
fn the_oldest_copy_comes_first() {
    let g = dupes(&Fixture::standard("dup-oldest"), 1024);
    assert_eq!(names_in(&g[0]), ["movie.mp4", "movie_copy.mp4"]);
    assert_eq!(names_in(&g[1]), ["report.pdf", "report_backup.pdf"]);
    assert_eq!(names_in(&g[2]), ["notes.txt", "notes_copy.txt"]);
}

#[test]
fn same_size_but_different_content_is_not_a_duplicate() {
    let g = dupes(&Fixture::standard("dup-near"), 1024);
    assert!(g.iter().all(|g| !names_in(g).iter().any(|n| n.starts_with("song"))), "song vs remix differ at byte 300000");
}

#[test]
fn every_stage_catches_its_kind_of_difference() {
    // Same size (1.5 MB) and same content except for ONE byte, placed where each stage looks.
    let f = Fixture::empty("dup-stages");
    let base = bytes(30, 1_500_000);
    write(&f.path("same_a.bin"), &base, DAY);
    write(&f.path("same_b.bin"), &base, 2 * DAY);
    for (name, offset) in [("head", 100), ("middle", 750_000), ("tail", 1_499_999), ("hole", 300_000)] {
        let mut other = base.clone();
        other[offset] ^= 1;
        write(&f.path(&format!("diff_{name}.bin")), &other, DAY);
    }
    let g = dupes(&f, 1);
    assert_eq!(g.len(), 1, "only the two really identical files: {g:#?}");
    assert_eq!(names_in(&g[0]), ["same_b.bin", "same_a.bin"], "older first");
}

#[test]
fn small_files_are_compared_completely() {
    let f = Fixture::empty("dup-small");
    let a = bytes(31, 40_000);
    let mut b = a.clone();
    b[39_999] ^= 1;
    write(&f.path("a1"), &a, DAY);
    write(&f.path("a2"), &a, DAY);
    write(&f.path("b"), &b, DAY);
    let g = dupes(&f, 1);
    assert_eq!((g.len(), g[0].files.len()), (1, 2));
}

#[test]
fn files_between_64kb_and_1mb_use_the_full_hash() {
    let f = Fixture::empty("dup-medium");
    let a = bytes(32, 500_000);
    let mut b = a.clone();
    b[250_000] ^= 1;
    write(&f.path("x1"), &a, DAY);
    write(&f.path("x2"), &a, DAY);
    write(&f.path("y"), &b, DAY);
    let g = dupes(&f, 1);
    assert_eq!((g.len(), g[0].files.len()), (1, 2));
}

#[test]
fn minimum_size_filters_small_files() {
    let f = Fixture::standard("dup-min");
    assert_eq!(dupes(&f, 100 * 1024).len(), 2, "notes (10 KB) are too small");
    assert_eq!(dupes(&f, 100 * 1024).iter().map(DupGroup::wasted).sum::<u64>(), WASTED_100KB);
    assert_eq!(dupes(&f, 1 << 20).len(), 1, "only the movie is above 1 MB");
    assert_eq!(dupes(&f, 10 << 20).len(), 0);
}

#[test]
fn empty_files_are_never_duplicates() {
    let f = Fixture::empty("dup-empty");
    write(&f.path("a"), b"", DAY);
    write(&f.path("b"), b"", DAY);
    assert!(dupes(&f, 0).is_empty());
}

#[test]
fn three_copies_waste_two_sizes() {
    let f = Fixture::empty("dup-three");
    let c = bytes(33, 50_000);
    for n in ["a", "b", "c"] {
        write(&f.path(n), &c, DAY);
    }
    let g = dupes(&f, 1);
    assert_eq!((g.len(), g[0].files.len(), g[0].wasted()), (1, 3, 100_000));
}

#[test]
fn identical_files_in_different_folders_are_found() {
    let f = Fixture::empty("dup-folders");
    let c = bytes(34, 70_000);
    write(&f.path("one/two/x.bin"), &c, DAY);
    write(&f.path("three/y.bin"), &c, DAY);
    assert_eq!(dupes(&f, 1).len(), 1);
}

#[test]
fn a_file_that_disappears_is_ignored() {
    let f = Fixture::empty("dup-vanish");
    let c = bytes(35, 80_000);
    write(&f.path("a"), &c, DAY);
    write(&f.path("b"), &c, DAY);
    let prog = Arc::new(Progress::default());
    let data = scan::scan(std::slice::from_ref(&f.root), &prog).unwrap();
    std::fs::remove_file(f.path("b")).unwrap();
    assert!(scan::find_duplicates(&data.files, 1, &prog).is_empty(), "the survivor has no partner");
}

#[test]
fn progress_reaches_the_total() {
    let f = Fixture::standard("dup-progress");
    let prog = Arc::new(Progress::default());
    let data = scan::scan(std::slice::from_ref(&f.root), &prog).unwrap();
    scan::find_duplicates(&data.files, 1024, &prog);
    let (done, total) = (prog.hash_done.load(Relaxed), prog.hash_total.load(Relaxed));
    assert!(total > 0 && done == total, "{done}/{total}");
}

#[test]
fn cancelling_stops_the_hashing() {
    let f = Fixture::standard("dup-cancel");
    let prog = Arc::new(Progress::default());
    let data = scan::scan(std::slice::from_ref(&f.root), &prog).unwrap();
    prog.cancel.store(true, Relaxed);
    assert!(scan::find_duplicates(&data.files, 1024, &prog).is_empty());
}

#[test]
fn many_same_size_files_with_different_content_give_nothing() {
    let f = Fixture::empty("dup-many");
    for i in 0..30 {
        write(&f.path(&format!("f{i}.bin")), &bytes(100 + i, 20_000), DAY);
    }
    assert!(dupes(&f, 1).is_empty());
}

#[test]
fn a_group_with_one_file_wastes_nothing() {
    let g = DupGroup { size: 10, files: vec![] };
    assert_eq!(g.wasted(), 0);
}
