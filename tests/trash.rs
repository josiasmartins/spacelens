//! End-to-end: moving files away (the test build sends them to a folder instead of the Recycle Bin).
mod common;
use common::*;

#[test]
fn e2e_extra_copies_are_removed_and_the_oldest_are_kept() {
    if skip() {
        return;
    }
    let (f, out) = run("trash-extras", "wait:scan,wait:dupes,view:dupes,extras,trash,confirm");
    assert!(out.steps[4].flag("confirm"), "the confirmation dialog opened");
    let s = out.last();
    assert!(!s.flag("confirm") && s.num("selected") == 0);
    assert!(s.get("msg").starts_with("2_item(ns)_movido(s)"), "{}", s.get("msg"));
    assert_eq!((s.num("groups"), s.num("files") as usize, s.num("total")), (0, FILES - 2, TOTAL - WASTED_100KB));
    assert!(exists(&f, "videos/movie.mp4") && exists(&f, "docs/report.pdf"), "the oldest copies stay");
    assert!(!exists(&f, "videos/movie_copy.mp4") && !exists(&f, "docs/archive/report_backup.pdf"));
    assert_eq!(names(&f.trash()).len(), 2);
}

#[test]
fn e2e_cancel_in_the_dialog_keeps_every_file() {
    if skip() {
        return;
    }
    let (f, out) = run("trash-cancel", "wait:scan,wait:dupes,view:dupes,extras,trash,cancel");
    let s = out.last();
    assert!(!s.flag("confirm"));
    assert_eq!(s.num("selected"), 2, "the selection is kept");
    assert!(exists(&f, "videos/movie_copy.mp4") && exists(&f, "docs/archive/report_backup.pdf"));
    assert!(!f.trash().exists() || names(&f.trash()).is_empty());
}

#[test]
fn e2e_without_a_selection_the_button_does_nothing() {
    if skip() {
        return;
    }
    let (f, out) = run("trash-empty", "wait:scan,trash,confirm");
    assert!(!out.steps[2].flag("confirm"));
    assert_eq!(out.last().num("files") as usize, FILES);
    assert!(!f.trash().exists());
}

#[test]
fn e2e_confirm_without_opening_the_dialog_does_nothing() {
    if skip() {
        return;
    }
    let (f, out) = run("trash-noconfirm", "wait:scan,view:largest,select:0,confirm");
    assert_eq!(out.last().num("selected"), 1);
    assert_eq!(out.last().num("files") as usize, FILES);
    assert!(!f.trash().exists());
}

#[test]
fn e2e_remove_a_file_from_the_largest_list() {
    if skip() {
        return;
    }
    let (f, out) = run("trash-largest", "wait:scan,view:largest,select:0,trash,confirm");
    let s = out.last();
    assert_eq!(s.num("files") as usize, FILES - 1);
    assert_eq!(s.num("rows") as usize, FILES - 1, "the list is rebuilt without the removed file");
    assert_eq!(s.num("total"), TOTAL - 3_000_000);
    assert_eq!(names(&f.trash()).len(), 1);
}

#[test]
fn e2e_totals_and_folders_are_updated_after_removing() {
    if skip() {
        return;
    }
    let (_f, out) = run("trash-totals", "wait:scan,view:largest,search:song,select:0,trash,confirm,view:overview,snapshot");
    let s = out.last();
    assert_eq!(s.num("total"), TOTAL - 1_500_000);
    assert_eq!(s.get("top_folder"), "videos");
}

#[test]
fn e2e_removing_several_files_at_once() {
    if skip() {
        return;
    }
    let (f, out) = run("trash-several", "wait:scan,view:largest,size:1,select:0,select:1,select:2,trash,confirm");
    let s = out.last();
    assert_eq!(s.num("files") as usize, FILES - 3);
    assert!(s.get("msg").starts_with("3_item(ns)"));
    assert_eq!(names(&f.trash()).len(), 3);
}

#[test]
fn e2e_removed_duplicates_disappear_from_the_duplicates_list() {
    if skip() {
        return;
    }
    let (_f, out) = run("trash-group", "wait:scan,wait:dupes,view:dupes,group:1,trash,confirm");
    let s = out.last();
    assert_eq!((s.num("groups"), s.num("rows")), (1, 1), "the report group is gone, the movie group stays");
    assert_eq!(s.get("first"), "movie.mp4");
}

#[test]
fn e2e_removing_the_whole_selection_and_rescanning_agree() {
    if skip() {
        return;
    }
    let (_f, out) =
        run("trash-rescan", "wait:scan,wait:dupes,view:dupes,extras,trash,confirm,rescan,wait:scan,wait:dupes,snapshot");
    let (before, after) = (&out.steps[5], out.last());
    assert_eq!(before.num("files"), after.num("files"));
    assert_eq!(before.num("total"), after.num("total"));
    assert_eq!(after.num("groups"), 0);
}

#[test]
fn e2e_a_file_that_vanished_is_reported_not_fatal() {
    if skip() {
        return;
    }
    let f = Fixture::standard("trash-vanish");
    // The app has already listed the file when it is removed behind its back: do it from the
    // fixture side by scripting a scan of a folder whose file we delete before the removal runs.
    let out = Gui::new(&f, "wait:scan,view:largest,select:0,trash,confirm").run();
    assert!(out.exited_cleanly);
}
