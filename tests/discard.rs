//! Removing files (to a folder, the way the tests and scripts do it).
mod common;
use common::*;
use spacelens::discard::{discard, Mode};

#[test]
fn files_are_moved_into_the_folder_and_reported_as_removed() {
    let f = Fixture::standard("discard-basic");
    let paths = vec![f.path("videos/movie_copy.mp4"), f.path("docs/notes.txt")];
    let out = discard(&paths, &Mode::MoveTo(f.trash()));
    assert!(out.error.is_none(), "{:?}", out.error);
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
    assert!(out.error.is_some());
}

#[test]
fn nothing_to_remove_is_fine() {
    let f = Fixture::empty("discard-none");
    let out = discard(&[], &Mode::MoveTo(f.trash()));
    assert!(out.error.is_none() && out.removed.is_empty());
}
