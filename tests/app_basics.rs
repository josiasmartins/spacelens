//! End-to-end: opening the real app, scanning from the command line / environment, rescanning.
mod common;
use common::*;

#[test]
fn e2e_scans_a_folder_and_shows_the_overview() {
    if skip() {
        return;
    }
    let (_f, out) = run("basics-scan", "wait:scan,snapshot");
    let s = &out.steps[1];
    assert_eq!(s.get("view"), "overview");
    assert_eq!(s.num("files") as usize, FILES, "{out:#?}", out = out.log);
    assert_eq!(s.num("total"), TOTAL);
    assert_eq!(s.num("dirs") as usize, DIRS);
    assert_eq!(s.num("errors"), 0);
    assert_eq!(s.get("top_ext"), "mp4", "the extension that weighs most");
    assert_eq!(s.get("top_folder"), "videos", "the heaviest folder");
    assert_eq!(s.get("roots"), "1");
    assert!(out.exited_cleanly, "the `exit` step closes the window");
}

#[test]
fn e2e_the_folder_can_come_from_the_command_line() {
    if skip() {
        return;
    }
    let f = Fixture::standard("basics-arg");
    let out = Gui::new(&f, "wait:scan,snapshot").arg(f.root.clone()).run();
    assert_eq!(out.last().num("files") as usize, FILES);
}

#[test]
fn e2e_without_a_folder_it_waits_on_the_welcome_screen() {
    if skip() {
        return;
    }
    let f = Fixture::standard("basics-welcome");
    let out = Gui::new(&f, "snapshot").scan(None).run();
    let s = out.last();
    assert_eq!((s.num("files"), s.flag("running"), s.get("roots")), (0, false, "0"), "nothing is scanned by itself");
}

#[test]
fn e2e_a_folder_that_does_not_exist_is_ignored() {
    if skip() {
        return;
    }
    let f = Fixture::standard("basics-badarg");
    let out = Gui::new(&f, "snapshot").arg(f.path("not-here")).run();
    assert_eq!((out.last().num("files"), out.last().flag("running")), (0, false));
}

#[test]
fn e2e_several_folders_are_analyzed_together() {
    if skip() {
        return;
    }
    let f = Fixture::standard("basics-multi");
    let other = Fixture::empty("basics-multi-b");
    write(&other.path("z/extra.bin"), &bytes(60, 5_000), DAY);
    let both = format!("{};{}", f.root.display(), other.root.display());
    let out = Gui::new(&f, "wait:scan,snapshot").scan(Some(both)).run();
    let s = out.last();
    assert_eq!(s.get("roots"), "2");
    assert_eq!(s.num("files") as usize, FILES + 1);
    assert_eq!(s.num("total"), TOTAL + 5_000);
}

#[test]
fn e2e_duplicates_are_found_in_the_background_after_the_summary() {
    if skip() {
        return;
    }
    let (_f, out) = run("basics-dupes", "wait:scan,wait:dupes,snapshot");
    let s = out.last();
    assert!(s.flag("dupes_ready") && !s.flag("running"));
    assert_eq!((s.num("groups"), s.num("wasted")), (2, WASTED_100KB), "default: files of 100 KB or more");
}

#[test]
fn e2e_the_minimum_duplicate_size_can_be_lowered() {
    if skip() {
        return;
    }
    let f = Fixture::standard("basics-dupmin");
    let out = Gui::new(&f, "wait:scan,wait:dupes,snapshot").env("SPACELENS_DUP_MIN", "0").run();
    assert_eq!((out.last().num("groups"), out.last().num("wasted")), (3, WASTED_1KB));
    let out = Gui::new(&f, "wait:scan,wait:dupes,snapshot").env("SPACELENS_DUP_MIN", "3").run();
    assert_eq!(out.last().num("groups"), 0, "nothing is above 10 MB");
}

#[test]
fn e2e_rescan_gives_the_same_result() {
    if skip() {
        return;
    }
    let (_f, out) = run("basics-rescan", "wait:scan,wait:dupes,rescan,wait:scan,wait:dupes,snapshot");
    let (before, after) = (&out.steps[1], out.last());
    assert_eq!(before.num("files"), after.num("files"));
    assert_eq!(before.num("groups"), after.num("groups"));
    assert_eq!(after.get("view"), "overview", "a new scan goes back to the overview");
}

#[test]
fn e2e_a_new_folder_can_be_scanned_from_inside_the_app() {
    if skip() {
        return;
    }
    let f = Fixture::standard("basics-newscan");
    let other = Fixture::empty("basics-newscan-b");
    write(&other.path("only.bin"), &bytes(61, 7_000), DAY);
    let script = format!("wait:scan,scan:{},wait:scan,snapshot", other.root.display());
    let out = Gui::new(&f, &script).run();
    let s = out.last();
    assert_eq!((s.num("files"), s.num("total"), s.get("roots")), (1, 7_000, "1"));
}

#[test]
fn e2e_new_changes_on_disk_show_up_after_a_rescan() {
    if skip() {
        return;
    }
    let f = Fixture::standard("basics-changes");
    let probe = f.path("probe.txt");
    // the script waits for the first scan, the test cannot touch the disk in between, so use two runs
    let first = Gui::new(&f, "wait:scan,snapshot").run();
    write(&probe, &bytes(62, 1_000), DAY);
    let second = Gui::new(&f, "wait:scan,snapshot").run();
    assert_eq!(second.last().num("files"), first.last().num("files") + 1);
    assert_eq!(second.last().num("total"), first.last().num("total") + 1_000);
}

#[test]
fn e2e_scanning_an_empty_folder_works() {
    if skip() {
        return;
    }
    let f = Fixture::empty("basics-empty");
    let out = Gui::new(&f, "wait:scan,wait:dupes,view:largest,view:folders,view:dupes,snapshot").run();
    let s = out.last();
    assert_eq!((s.num("files"), s.num("rows"), s.num("groups")), (0, 0, 0));
}
