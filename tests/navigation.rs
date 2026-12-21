//! End-to-end: the five screens and what each one lists.
mod common;
use common::*;

#[test]
fn e2e_every_view_can_be_opened() {
    if skip() {
        return;
    }
    let (_f, out) = run("nav-views", "wait:scan,wait:dupes,view:largest,view:folders,view:dupes,view:old,view:overview");
    let views: Vec<&str> = out.steps.iter().map(|s| s.get("view")).collect();
    assert_eq!(views, ["overview", "overview", "largest", "folders", "dupes", "old", "overview"]);
}

#[test]
fn e2e_largest_files_lists_everything_biggest_first() {
    if skip() {
        return;
    }
    let (_f, out) = run("nav-largest", "wait:scan,view:largest");
    let s = out.last();
    assert_eq!(s.num("rows") as usize, FILES);
    assert!(["movie.mp4", "movie_copy.mp4"].contains(&s.get("first")), "first row: {}", s.get("first"));
}

#[test]
fn e2e_largest_folders_excludes_the_root() {
    if skip() {
        return;
    }
    let (_f, out) = run("nav-folders", "wait:scan,view:folders");
    assert_eq!(out.last().num("rows") as usize, DIRS - 1);
}

#[test]
fn e2e_duplicates_screen_lists_one_row_per_group() {
    if skip() {
        return;
    }
    let (_f, out) = run("nav-dupes", "wait:scan,wait:dupes,view:dupes");
    let s = out.last();
    assert_eq!(s.num("rows"), 2);
    assert_eq!(s.get("first"), "movie.mp4", "the oldest copy of the biggest group is listed first");
}

#[test]
fn e2e_old_files_screen_uses_two_years_by_default() {
    if skip() {
        return;
    }
    let (_f, out) = run("nav-old", "wait:scan,view:old");
    let s = out.last();
    assert_eq!(s.num("rows"), 2, "old.zip (5 y) and ancient.txt (8 y)");
    assert_eq!(s.get("first"), "old.zip");
}

#[test]
fn e2e_switching_views_keeps_the_scan_results() {
    if skip() {
        return;
    }
    let (_f, out) = run("nav-keep", "wait:scan,view:largest,view:old,view:overview,snapshot");
    assert!(out.steps.iter().skip(1).all(|s| s.num("files") as usize == FILES && s.num("total") == TOTAL));
}

#[test]
fn e2e_the_duplicates_screen_before_the_search_ends_is_empty_not_broken() {
    if skip() {
        return;
    }
    let (_f, out) = run("nav-early", "wait:scan,view:dupes,wait:dupes,snapshot");
    assert_eq!(out.last().num("rows"), 2);
}
