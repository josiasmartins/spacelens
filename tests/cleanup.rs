//! End-to-end: the "Limpeza" screen.
mod common;
use common::*;

fn run_clean(f: &Fixture, script: &str) -> Outcome {
    Gui::new(f, script).scan(None).env("SPACELENS_CLEAN_ROOT", &f.root.display().to_string()).run()
}

#[test]
fn e2e_the_screen_analyzes_without_a_disk_scan_and_preselects_the_safe_items() {
    if skip() {
        return;
    }
    let f = Fixture::junk("ui-clean-open");
    let out = run_clean(&f, "view:clean,wait:clean,snapshot");
    let s = out.last();
    assert_eq!((s.get("view"), s.num("rows"), s.num("clean_kinds")), ("cleanup", 7, 5), "{}", out.log);
    assert_eq!(s.num("clean_bytes"), JUNK_SAFE_BYTES);
}

#[test]
fn e2e_cleaning_removes_the_safe_items_and_keeps_the_rest() {
    if skip() {
        return;
    }
    let f = Fixture::junk("ui-clean-run");
    let out = run_clean(&f, "view:clean,wait:clean,clean,clean-ok,wait:clean,snapshot");
    let s = out.last();
    assert!(s.get("msg").starts_with("Limpeza_concluída"), "{}", s.get("msg"));
    assert!(!exists(&f, "AppData/Local/Temp/old.tmp"));
    assert!(exists(&f, "Downloads/old-setup.exe"), "installers need the user's choice");
    assert!(exists(&f, "AppData/Local/npm-cache/_cacache/pkg.tgz"));
    for keep in JUNK_KEPT {
        assert!(exists(&f, keep), "{keep}");
    }
    assert_eq!(s.num("rows"), 2, "only the two review items remain");
}

#[test]
fn e2e_cancel_deletes_nothing() {
    if skip() {
        return;
    }
    let f = Fixture::junk("ui-clean-cancel");
    let out = run_clean(&f, "view:clean,wait:clean,clean,clean-cancel,clean-ok");
    assert!(!out.last().flag("clean_confirm"));
    assert!(exists(&f, "AppData/Local/Temp/old.tmp"));
}

#[test]
fn e2e_the_user_can_add_and_remove_categories() {
    if skip() {
        return;
    }
    let f = Fixture::junk("ui-clean-toggle");
    // 6 = installers, 0 = temporary files
    let out = run_clean(&f, "view:clean,wait:clean,toggle:6,toggle:0,clean,clean-ok,wait:clean");
    assert!(!exists(&f, "Downloads/old-setup.exe"));
    assert!(exists(&f, "AppData/Local/Temp/old.tmp"));
    assert_eq!(names(&f.trash()).len(), 1);
    assert!(out.exited_cleanly);
}

#[test]
fn e2e_nothing_selected_means_no_confirmation() {
    if skip() {
        return;
    }
    let f = Fixture::junk("ui-clean-none");
    let out = run_clean(&f, "view:clean,wait:clean,toggle:0,toggle:1,toggle:2,toggle:3,toggle:4,clean");
    assert!(!out.last().flag("clean_confirm"));
    assert_eq!(out.last().num("clean_bytes"), 0);
}

#[test]
fn e2e_a_scripted_run_without_a_fake_profile_never_sees_real_files() {
    if skip() {
        return;
    }
    let f = Fixture::junk("ui-clean-guard");
    let out = Gui::new(&f, "view:clean,wait:clean,snapshot").scan(None).run();
    assert_eq!((out.last().num("rows"), out.last().num("clean_bytes")), (0, 0));
}

#[test]
fn e2e_deep_cleanup_shows_more_but_selects_nothing_extra_by_itself() {
    if skip() {
        return;
    }
    let f = Fixture::deep("ui-deep-open");
    let out = run_clean(&f, "view:clean,wait:clean,deep,wait:clean,snapshot");
    let s = out.last();
    assert!(s.flag("deep"));
    assert_eq!((s.num("rows"), s.num("clean_kinds")), (12, 5), "{}", out.log);
}

#[test]
fn e2e_select_all_and_clean_everything_deep() {
    if skip() {
        return;
    }
    let f = Fixture::deep("ui-deep-run");
    run_clean(&f, "view:clean,wait:clean,deep,wait:clean,all,clean,clean-ok,wait:clean");
    assert!(!exists(&f, "code/rust/target") && !exists(&f, "NVIDIA/driver.exe"));
    for keep in DEEP_KEPT {
        assert!(exists(&f, keep), "{keep}");
    }
}
