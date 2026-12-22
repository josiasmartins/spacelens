//! Removing files (to a folder, the way the tests and scripts do it).
mod common;
use common::*;
use spacelens::discard::{delete_permanently, discard, Failure, Mode};

#[test]
fn files_are_moved_into_the_folder_and_reported_as_removed() {
    let f = Fixture::standard("discard-basic");
    let paths = vec![f.path("videos/movie_copy.mp4"), f.path("docs/notes.txt")];
    let out = discard(&paths, &Mode::MoveTo(f.trash()));
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    assert_eq!(out.removed.len(), 2);
    assert!(!exists(&f, "videos/movie_copy.mp4") && !exists(&f, "docs/notes.txt"));
    assert!(exists(&f, "videos/movie.mp4"), "the rest is untouched");
    assert_eq!(names(&f.trash()).len(), 2);
}

#[test]
fn same_names_from_different_folders_do_not_overwrite_each_other() {
    let f = Fixture::empty("discard-clash");
    write(&f.path("a/same.txt"), b"one", DAY);
    write(&f.path("b/same.txt"), b"two", DAY);
    let out = discard(&[f.path("a/same.txt"), f.path("b/same.txt")], &Mode::MoveTo(f.trash()));
    assert_eq!(out.removed.len(), 2);
    let moved = names(&f.trash());
    assert_eq!(moved.len(), 2, "{moved:?}");
}

#[test]
fn content_survives_the_move() {
    let f = Fixture::empty("discard-content");
    write(&f.path("x.bin"), &bytes(90, 1234), DAY);
    discard(&[f.path("x.bin")], &Mode::MoveTo(f.trash()));
    let moved = std::fs::read(f.trash().join(&names(&f.trash())[0])).unwrap();
    assert_eq!(moved, bytes(90, 1234));
}

#[test]
fn a_missing_file_is_reported_as_an_error() {
    let f = Fixture::empty("discard-missing");
    let out = discard(&[f.path("ghost.txt")], &Mode::MoveTo(f.trash()));
    assert_eq!(out.failed.len(), 1);
}

#[test]
fn nothing_to_remove_is_fine() {
    let f = Fixture::empty("discard-none");
    let out = discard(&[], &Mode::MoveTo(f.trash()));
    assert!(out.failed.is_empty() && out.removed.is_empty());
}

#[test]
fn the_windows_error_for_oversized_files_is_recognized() {
    // the exact text a user saw
    let msg = r#"Error during a `trash` operation: Os { code: -2144927689, description: "windows error: C:\\Temp\\rpcs3_vm_sparse.tmp: the item is too large for the Recycle Bin (0x80270037) (and 1 more item(s))" }"#;
    assert_eq!(Failure::from_message(msg), Failure::TooLarge);
    assert!(!Failure::TooLarge.explain().contains("0x"), "users never see error codes");
}

#[test]
fn other_errors_are_classified() {
    assert_eq!(Failure::from_message("used (os error 32)"), Failure::InUse);
    assert_eq!(Failure::from_message("Access is denied. (os error 5)"), Failure::Denied);
    assert_eq!(Failure::from_message("strange"), Failure::Other("strange".into()));
}

#[test]
fn one_refused_file_does_not_stop_the_others() {
    let f = Fixture::empty("discard-limit");
    write(&f.path("big.bin"), &bytes(91, 5_000), DAY);
    write(&f.path("small.bin"), &bytes(92, 10), DAY);
    let out = discard(&[f.path("big.bin"), f.path("small.bin")], &Mode::MoveToLimited(f.trash(), 1_000));
    assert_eq!(out.failed, vec![(f.path("big.bin"), Failure::TooLarge)]);
    assert_eq!(out.removed.len(), 1);
    assert!(exists(&f, "big.bin") && !exists(&f, "small.bin"));
}

#[test]
fn permanent_deletion_reports_what_it_could_not_delete() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = Fixture::empty("discard-permanent");
    write(&f.path("free.bin"), b"a", DAY);
    write(&f.path("locked.bin"), b"b", DAY);
    let _lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(f.path("locked.bin")).unwrap();
    let out = delete_permanently(&[f.path("free.bin"), f.path("locked.bin")]);
    assert_eq!(out.failed, vec![(f.path("locked.bin"), Failure::InUse)]);
    assert!(!exists(&f, "free.bin") && exists(&f, "locked.bin"));
}
