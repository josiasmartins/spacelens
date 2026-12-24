//! What the cleanup picks up, what it must never touch, and how it deletes.
mod common;
use common::*;
use spacelens::{
    cleanup::{clean, find, Group, Kind, Places},
    discard::{Failure, Mode},
};

fn group(groups: &[Group], kind: Kind) -> Vec<String> {
    let mut v: Vec<String> = groups
        .iter()
        .filter(|g| g.kind == kind)
        .flat_map(|g| g.files.iter().map(|f| f.path.file_name().unwrap().to_string_lossy().into_owned()))
        .collect();
    v.sort();
    v
}

#[test]
fn each_kind_finds_its_own_junk() {
    let f = Fixture::junk("clean-find");
    let g = find(&Places::under(&f.root), false);
    assert_eq!(group(&g, Kind::Temp), ["old.tmp", "setup.log"]);
    assert_eq!(group(&g, Kind::BrowserCache), ["f_000001", "ff_entry"]);
    assert_eq!(group(&g, Kind::Thumbnails), ["thumbcache_256.db"]);
    assert_eq!(group(&g, Kind::CrashReports), ["app.dmp"]);
    assert_eq!(group(&g, Kind::ShaderCache), ["shader.bin"]);
    assert_eq!(group(&g, Kind::DevCache), ["pkg.tgz"]);
    assert_eq!(group(&g, Kind::Installers), ["old-setup.exe"]);
}

#[test]
fn cleaning_everything_never_touches_personal_files() {
    let f = Fixture::junk("clean-personal");
    let g = find(&Places::under(&f.root), false);
    let out = clean(&g, &Mode::MoveTo(f.trash()));
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    for keep in JUNK_KEPT {
        assert!(exists(&f, keep), "{keep} must survive");
    }
    assert!(find(&Places::under(&f.root), false).is_empty());
}

#[test]
fn only_installers_go_to_the_recycle_bin() {
    let f = Fixture::junk("clean-bin");
    clean(&find(&Places::under(&f.root), false), &Mode::MoveTo(f.trash()));
    let moved = names(&f.trash());
    assert_eq!(moved.len(), 1, "{moved:?}");
    assert!(moved[0].ends_with("old-setup.exe"));
}

#[test]
fn a_file_in_use_is_kept_and_reported() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = Fixture::junk("clean-inuse");
    let locked = f.path("AppData/Local/Temp/old.tmp");
    let _lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(&locked).unwrap();
    let out = clean(&find(&Places::under(&f.root), false), &Mode::MoveTo(f.trash()));
    assert_eq!(out.failed, vec![(locked.clone(), Failure::InUse)]);
    assert!(locked.exists() && !exists(&f, "AppData/Local/Temp/sub/setup.log"));
}

#[test]
fn a_junction_inside_temp_is_not_followed() {
    let f = Fixture::junk("clean-junction");
    write(&f.path("Documents/old-photo.jpg"), b"x", 90 * DAY);
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(f.root.join("AppData").join("Local").join("Temp").join("link"))
        .arg(f.root.join("Documents"))
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "could not create the junction");
    clean(&find(&Places::under(&f.root), false), &Mode::MoveTo(f.trash()));
    assert!(exists(&f, "Documents/old-photo.jpg") && exists(&f, "Documents/thesis.docx"));
}

#[test]
fn an_empty_profile_has_nothing_to_clean() {
    let f = Fixture::empty("clean-empty");
    assert!(find(&Places::under(&f.root), false).is_empty());
    assert!(find(&Places::default(), true).is_empty());
}

#[test]
fn only_caches_and_temporaries_are_preselected() {
    assert!(!Kind::Installers.is_safe() && !Kind::DevCache.is_safe());
    assert!(!Kind::Installers.is_permanent());
    assert!(Kind::Temp.is_safe() && Kind::BrowserCache.is_safe());
}

// ---- deep cleanup ----

#[test]
fn deep_kinds_are_only_searched_when_asked_and_never_preselected() {
    let f = Fixture::deep("deep-optin");
    assert!(find(&Places::under(&f.root), false).iter().all(|g| !g.kind.is_deep()));
    let deep = find(&Places::under(&f.root), true);
    assert_eq!(deep.iter().filter(|g| g.kind.is_deep()).count(), 5);
    assert!(deep.iter().filter(|g| g.kind.is_deep()).all(|g| !g.kind.is_safe()));
}

#[test]
fn only_idle_and_proven_build_folders_are_picked() {
    let f = Fixture::deep("deep-builds");
    let g = find(&Places::under(&f.root), true);
    assert_eq!(group(&g, Kind::BuildFolders), ["CACHEDIR.TAG", "app.exe", "index.js"]);
    let files = &g.iter().find(|g| g.kind == Kind::BuildFolders).unwrap().files;
    let mut folders: Vec<_> = spacelens::cleanup::output_folders(files).into_iter().map(|(p, _)| p).collect();
    folders.sort();
    assert_eq!(folders, [f.path("code/rust/target"), f.path("code/web/node_modules")]);
}

#[test]
fn a_full_deep_cleanup_keeps_source_code_and_documents() {
    let f = Fixture::deep("deep-all");
    let out = clean(&find(&Places::under(&f.root), true), &Mode::MoveTo(f.trash()));
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    for keep in DEEP_KEPT.iter().chain(JUNK_KEPT.iter()) {
        assert!(exists(&f, keep), "{keep} must survive");
    }
    for gone in ["code/web/node_modules", "code/rust/target", "$Recycle.Bin/S-1-5-21/$RAAA"] {
        assert!(!exists(&f, gone), "{gone} should be gone, folders included");
    }
    assert!(exists(&f, "$Recycle.Bin/S-1-5-21"), "the user's bin folder itself stays");
}
