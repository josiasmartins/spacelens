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
    let g = find(&Places::under(&f.root));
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
    let g = find(&Places::under(&f.root));
    let out = clean(&g, &Mode::MoveTo(f.trash()));
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    for keep in JUNK_KEPT {
        assert!(exists(&f, keep), "{keep} must survive");
    }
    assert!(find(&Places::under(&f.root)).is_empty());
}

#[test]
fn only_installers_go_to_the_recycle_bin() {
    let f = Fixture::junk("clean-bin");
    clean(&find(&Places::under(&f.root)), &Mode::MoveTo(f.trash()));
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
    let out = clean(&find(&Places::under(&f.root)), &Mode::MoveTo(f.trash()));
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
    clean(&find(&Places::under(&f.root)), &Mode::MoveTo(f.trash()));
    assert!(exists(&f, "Documents/old-photo.jpg") && exists(&f, "Documents/thesis.docx"));
}

#[test]
fn an_empty_profile_has_nothing_to_clean() {
    let f = Fixture::empty("clean-empty");
    assert!(find(&Places::under(&f.root)).is_empty());
    assert!(find(&Places::default()).is_empty());
}

#[test]
fn only_caches_and_temporaries_are_preselected() {
    assert!(!Kind::Installers.is_safe() && !Kind::DevCache.is_safe());
    assert!(!Kind::Installers.is_permanent());
    assert!(Kind::Temp.is_safe() && Kind::BrowserCache.is_safe());
}
