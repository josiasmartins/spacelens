//! Which files trigger a warning before being deleted.
use spacelens::protect::{assess, Level};
use std::path::Path;

fn level(path: &str) -> Option<Level> {
    assess(Path::new(path), None).map(|r| r.level)
}

#[test]
fn windows_files_are_critical() {
    for p in [
        r"C:\pagefile.sys",
        r"C:\hiberfil.sys",
        r"D:\swapfile.sys",
        r"C:\bootmgr",
        r"C:\Windows\System32\ntoskrnl.exe",
        r"c:\WINDOWS\explorer.exe",
        r"C:\EFI\Microsoft\Boot\bootmgfw.efi",
        r"C:\System Volume Information\x",
        r"C:\Users\ana\NTUSER.DAT",
        r"C:\Users\ana\AppData\Local\Microsoft\Windows\UsrClass.dat",
    ] {
        assert_eq!(level(p), Some(Level::Critical), "{p}");
    }
}

#[test]
fn program_data_and_virtual_disks_are_warnings() {
    for p in [
        r"C:\Program Files\App\app.exe",
        r"C:\Program Files (x86)\App\data.bin",
        r"C:\ProgramData\App\db.sqlite",
        r"C:\Users\ana\AppData\Roaming\App\settings.json",
        r"C:\Users\ana\AppData\Local\Docker\wsl\disk\docker_data.vhdx",
        r"D:\VMs\linux.vmdk",
        r"D:\Games\game\engine.dll",
    ] {
        assert_eq!(level(p), Some(Level::Warning), "{p}");
    }
}

#[test]
fn personal_and_temporary_files_do_not_warn() {
    for p in [
        r"C:\Users\ana\Videos\movie.mp4",
        r"C:\Users\ana\Downloads\setup.exe",
        r"C:\Users\ana\AppData\Local\Temp\rpcs3_vm_sparse.tmp",
        r"D:\backup\pagefile.sys.txt",
        r"D:\photos\windows\view.jpg",
        r"C:\Users\ana\Program Files notes.txt",
    ] {
        assert_eq!(level(p), None, "{p}");
    }
}

#[test]
fn every_warning_explains_itself() {
    let risk = assess(Path::new(r"C:\pagefile.sys"), None).unwrap();
    assert!(risk.reason.contains("Memória virtual"));
}

#[test]
fn a_fake_system_root_works_like_a_drive() {
    let root = Path::new(r"C:\Users\ana\AppData\Local\Temp\fake");
    assert!(assess(&root.join("pagefile.sys"), Some(root)).is_some());
    assert!(assess(&root.join("notes.txt"), Some(root)).is_none());
}
