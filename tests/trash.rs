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

// ---- regression: "the item is too large for the Recycle Bin" ----

/// Limit that only the two 3 MB movies exceed.
const BIN_LIMIT: &str = "2500000";

#[test]
fn e2e_a_file_too_large_for_the_bin_is_offered_for_permanent_deletion() {
    if skip() {
        return;
    }
    let f = Fixture::standard("trash-toolarge");
    // the two biggest rows (movies, too large) and one that fits
    let script = "wait:scan,view:largest,select:0,select:1,select:2,trash,confirm,permanent";
    let out = Gui::new(&f, script).env("SPACELENS_TRASH_MAX_BYTES", BIN_LIMIT).run();
    let refused = &out.steps[out.steps.len() - 2];
    assert_eq!(refused.num("too_large"), 2, "{}", out.log);
    assert_eq!(refused.num("files") as usize, FILES - 1, "what fits is removed, the rest stays listed");
    assert!(refused.get("msg").contains("grande_demais_para_a_Lixeira"), "{}", refused.get("msg"));
    assert!(!refused.get("msg").contains("Os_{"), "no technical dump for the user");
    let s = out.last();
    assert_eq!((s.num("too_large"), s.num("files") as usize), (0, FILES - 3));
    assert!(s.get("msg").contains("apagado(s)_permanentemente"));
    assert!(!exists(&f, "videos/movie.mp4") && !exists(&f, "videos/movie_copy.mp4"));
    assert_eq!(names(&f.trash()).len(), 1);
}

#[test]
fn e2e_a_too_large_file_is_kept_unless_the_user_agrees() {
    if skip() {
        return;
    }
    let f = Fixture::standard("trash-toolarge-keep");
    let out = Gui::new(&f, "wait:scan,view:largest,select:0,trash,confirm,keep,permanent")
        .env("SPACELENS_TRASH_MAX_BYTES", BIN_LIMIT)
        .run();
    assert_eq!((out.last().num("too_large"), out.last().num("files") as usize), (0, FILES));
    assert!(exists(&f, "videos/movie.mp4") && exists(&f, "videos/movie_copy.mp4"));
}

#[test]
fn e2e_a_file_in_use_is_explained_and_kept() {
    if skip() {
        return;
    }
    use std::os::windows::fs::OpenOptionsExt;
    let f = Fixture::standard("trash-inuse");
    let _lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(f.path("old/old.zip")).unwrap();
    let out = Gui::new(&f, "wait:scan,view:largest,search:old.zip,select:0,trash,confirm").run();
    let s = out.last();
    assert!(s.get("msg").contains("está_em_uso"), "{}", s.get("msg"));
    assert_eq!((s.num("files") as usize, s.num("too_large")), (FILES, 0));
    assert!(exists(&f, "old/old.zip"));
}

// ---- warnings for files the system relies on ----

/// The fixture root plays the role of `C:\`.
fn system_fixture(name: &str) -> Fixture {
    let f = Fixture::standard(name);
    write(&f.path("pagefile.sys"), &bytes(80, 4_000_000), DAY);
    write(&f.path("Program Files/App/app.dll"), &bytes(81, 3_500_000), DAY);
    f
}

fn run_system(f: &Fixture, script: &str) -> Outcome {
    Gui::new(f, script).env("SPACELENS_SYSTEM_ROOT", &f.root.display().to_string()).run()
}

#[test]
fn e2e_deleting_a_system_file_warns_and_needs_an_acknowledgement() {
    if skip() {
        return;
    }
    let f = system_fixture("risk-blocked");
    let out = run_system(&f, "wait:scan,view:largest,search:pagefile,select:0,trash,confirm");
    let s = out.last();
    assert!(s.flag("confirm"), "the dialog stays open");
    assert_eq!((s.num("risks"), s.num("critical")), (1, 1));
    assert!(exists(&f, "pagefile.sys"), "nothing is removed without the acknowledgement");
}

#[test]
fn e2e_after_acknowledging_the_warning_the_removal_happens() {
    if skip() {
        return;
    }
    let f = system_fixture("risk-ack");
    let out = run_system(&f, "wait:scan,view:largest,search:app.dll,select:0,trash,ack,confirm");
    assert_eq!(out.steps[out.steps.len() - 2].num("critical"), 0, "a program file is a warning, not critical");
    assert!(!out.last().flag("confirm"));
    assert!(!exists(&f, "Program Files/App/app.dll"));
}

#[test]
fn e2e_the_acknowledgement_is_asked_again_every_time() {
    if skip() {
        return;
    }
    let f = system_fixture("risk-again");
    let out = run_system(&f, "wait:scan,view:largest,search:pagefile,select:0,trash,ack,cancel,trash,confirm");
    assert!(out.last().flag("confirm"));
    assert!(exists(&f, "pagefile.sys"));
}

#[test]
fn e2e_ordinary_files_need_no_acknowledgement() {
    if skip() {
        return;
    }
    let f = system_fixture("risk-none");
    let out = run_system(&f, "wait:scan,view:largest,search:report.pdf,select:0,trash");
    assert_eq!(out.last().num("risks"), 0);
}
