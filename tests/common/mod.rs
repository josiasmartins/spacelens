//! Shared helpers for the tests: a deterministic file-tree fixture and a harness that opens the
//! real `spacelens.exe` with a button-press script and reads back the state it logs.
#![allow(dead_code)]

use std::{
    collections::HashMap,
    ffi::OsString,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Condvar, Mutex},
    time::{Duration, Instant, SystemTime},
};

// ---------------------------------------------------------------------------------------------
// Fixture
// ---------------------------------------------------------------------------------------------

pub const DAY: u64 = 86_400;
pub const YEAR: u64 = 365 * DAY;

/// Number of files / folders / bytes the standard fixture contains.
pub const FILES: usize = 14;
pub const DIRS: usize = 11; // the root counts too
pub const TOTAL: u64 = 11_526_300;
/// Space wasted by duplicates of at least 100 KB (movie + report) and of at least 1 KB (+ notes).
pub const WASTED_100KB: u64 = 3_200_000;
pub const WASTED_1KB: u64 = 3_210_000;

/// Deterministic pseudo random bytes (the same seed always gives the same content).
pub fn bytes(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 24) as u8
        })
        .collect()
}

pub fn write(path: &Path, content: &[u8], age_secs: u64) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
    set_age(path, age_secs);
}

/// Pretends the file was last modified `age_secs` ago.
pub fn set_age(path: &Path, age_secs: u64) {
    let file = fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(age_secs)).unwrap();
}

/// A temporary folder that is deleted when dropped.
pub struct Fixture {
    pub root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.root.parent().unwrap());
    }
}

impl Fixture {
    /// An empty folder named after the test.
    pub fn empty(name: &str) -> Fixture {
        let base = std::env::temp_dir().join(format!("spacelens-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("data");
        fs::create_dir_all(&root).unwrap();
        Fixture { root }
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// Where the tests ask the app to move deleted files instead of using the Recycle Bin.
    pub fn trash(&self) -> PathBuf {
        self.root.parent().unwrap().join("trash")
    }

    /// The standard tree:
    ///
    /// ```text
    /// videos/movie.mp4            3.0 MB  (older)        videos/movie_copy.mp4   identical copy
    /// docs/report.pdf             200 KB  (older)        docs/archive/report_backup.pdf  copy
    /// docs/notes.txt              10 KB   (older)        docs/notes_copy.txt     copy
    /// music/song.mp3              1.5 MB                 music/song_remix.mp3    same size, differs at 300 000
    /// old/old.zip                 2 MB, 5 years old      old/ancient.txt         5 KB, 8 years old
    /// empty.txt (0 B)   unicode/ação.txt (1000 B)   docs/LICENSE (no extension)   nested/a/b/c/deep.bin 100 KB
    /// ```
    pub fn standard(name: &str) -> Fixture {
        let f = Fixture::empty(name);
        let movie = bytes(1, 3_000_000);
        write(&f.path("videos/movie.mp4"), &movie, 3 * DAY);
        write(&f.path("videos/movie_copy.mp4"), &movie, DAY);
        let report = bytes(2, 200_000);
        write(&f.path("docs/report.pdf"), &report, 3 * DAY);
        write(&f.path("docs/archive/report_backup.pdf"), &report, DAY);
        let notes = bytes(3, 10_000);
        write(&f.path("docs/notes.txt"), &notes, 3 * DAY);
        write(&f.path("docs/notes_copy.txt"), &notes, DAY);
        let song = bytes(4, 1_500_000);
        write(&f.path("music/song.mp3"), &song, DAY);
        let mut remix = song.clone();
        remix[300_000] ^= 0xFF;
        write(&f.path("music/song_remix.mp3"), &remix, DAY);
        write(&f.path("old/old.zip"), &bytes(5, 2_000_000), 5 * YEAR);
        write(&f.path("old/ancient.txt"), &bytes(6, 5_000), 8 * YEAR);
        write(&f.path("empty.txt"), b"", DAY);
        write(&f.path("unicode/ação.txt"), &bytes(7, 1_000), DAY);
        write(&f.path("docs/LICENSE"), &bytes(9, 300), DAY);
        write(&f.path("nested/a/b/c/deep.bin"), &bytes(8, 100_000), DAY);
        f
    }
}

// ---------------------------------------------------------------------------------------------
// GUI harness
// ---------------------------------------------------------------------------------------------

/// Tests that open a window are skipped when `SPACELENS_SKIP_GUI_TESTS` is set (GitHub runners have no GPU).
pub fn skip() -> bool {
    std::env::var_os("SPACELENS_SKIP_GUI_TESTS").is_some()
}

/// At most 4 windows open at the same time, otherwise the computer chokes and tests time out.
static SLOTS: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

struct Slot;

impl Slot {
    fn take() -> Slot {
        let mut n = SLOTS.0.lock().unwrap();
        while *n >= 4 {
            n = SLOTS.1.wait(n).unwrap();
        }
        *n += 1;
        Slot
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        *SLOTS.0.lock().unwrap() -= 1;
        SLOTS.1.notify_one();
    }
}

/// The state SpaceLens logged after one scripted step.
#[derive(Debug, Clone)]
pub struct State {
    pub step: String,
    kv: HashMap<String, String>,
}

impl State {
    pub fn get(&self, key: &str) -> &str {
        self.kv.get(key).unwrap_or_else(|| panic!("no '{key}' in {self:#?}"))
    }
    pub fn num(&self, key: &str) -> u64 {
        self.get(key).parse().unwrap_or_else(|_| panic!("'{key}' is not a number in {self:#?}"))
    }
    pub fn flag(&self, key: &str) -> bool {
        self.get(key) == "true"
    }
}

fn parse(log: &str) -> Vec<State> {
    log.lines()
        .filter_map(|l| l.strip_prefix("step "))
        .filter(|l| !l.contains(" exit | "))
        .map(|l| {
            let (head, rest) = l.split_once(" | ").expect("malformed state line");
            let kv = rest.split(' ').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
            State { step: head.split_once(' ').map(|x| x.1).unwrap_or(head).to_string(), kv }
        })
        .collect()
}

/// Builder for one run of the real application.
pub struct Gui<'a> {
    fixture: &'a Fixture,
    script: String,
    env: Vec<(String, String)>,
    args: Vec<OsString>,
    scan: Option<String>,
    timeout: u64,
}

pub struct Outcome {
    pub steps: Vec<State>,
    pub log: String,
    pub exited_cleanly: bool,
}

impl Outcome {
    /// State after the last scripted step.
    pub fn last(&self) -> &State {
        self.steps.last().expect("the script logged nothing")
    }
}

impl<'a> Gui<'a> {
    /// Analyzes the whole fixture root; `script` is a comma separated list of steps (`exit` is added).
    pub fn new(fixture: &'a Fixture, script: &str) -> Self {
        Gui {
            fixture,
            script: script.to_string(),
            env: vec![],
            args: vec![],
            scan: Some(fixture.root.display().to_string()),
            timeout: 60,
        }
    }
    pub fn env(mut self, k: &str, v: &str) -> Self {
        self.env.push((k.into(), v.into()));
        self
    }
    /// Pass the folder as a command line argument instead of `SPACELENS_SCAN`.
    pub fn arg(mut self, a: impl Into<OsString>) -> Self {
        self.args.push(a.into());
        self.scan = None;
        self
    }
    /// What to put in `SPACELENS_SCAN` (`None` = nothing: the welcome screen).
    pub fn scan(mut self, roots: Option<String>) -> Self {
        self.scan = roots;
        self
    }

    pub fn run(self) -> Outcome {
        let _slot = Slot::take();
        let dir = self.fixture.root.parent().unwrap();
        let log_path = dir.join(format!("log-{}.txt", self.script.len() + self.args.len()));
        let _ = fs::remove_file(&log_path);
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_spacelens"));
        cmd.env("SPACELENS_SCRIPT", format!("{},exit", self.script))
            .env("SPACELENS_LOG", &log_path)
            .env("SPACELENS_TRASH_DIR", self.fixture.trash())
            .args(&self.args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(scan) = &self.scan {
            cmd.env("SPACELENS_SCAN", scan);
        }
        for (k, v) in &self.env {
            cmd.env(k, v);
        }
        let mut child = Guard(cmd.spawn().expect("could not start spacelens.exe"));
        let end = Instant::now() + Duration::from_secs(self.timeout);
        let mut exited_cleanly = false;
        while Instant::now() < end {
            if let Some(status) = child.0.try_wait().unwrap() {
                exited_cleanly = status.success();
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let log = fs::read_to_string(&log_path).unwrap_or_default();
        if !log.contains("script done") && !exited_cleanly {
            panic!("the script did not finish in {} s. Log so far:\n{log}", self.timeout);
        }
        Outcome { steps: parse(&log), log, exited_cleanly }
    }
}

struct Guard(Child);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Opens the app on the whole standard fixture and runs `script`.
pub fn run(name: &str, script: &str) -> (Fixture, Outcome) {
    let f = Fixture::standard(name);
    let out = Gui::new(&f, script).run();
    (f, out)
}

/// Names of the files directly inside `dir`, sorted.
pub fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        fs::read_dir(dir).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

pub fn exists(f: &Fixture, rel: &str) -> bool {
    f.path(rel).exists()
}

/// Keeps `File` in scope for tests that only need to create empty files.
pub fn touch(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    File::create(path).unwrap();
}

// ---------------------------------------------------------------------------------------------
// Fake user profile for the cleanup
// ---------------------------------------------------------------------------------------------

/// Bytes of the junk in `Fixture::junk` that is safe to delete (pre-selected).
pub const JUNK_SAFE_BYTES: u64 = 1000 + 500 + 2000 + 300 + 400 + 600 + 700;

/// Files of `Fixture::junk` that no cleanup may ever delete.
pub const JUNK_KEPT: [&str; 7] = [
    "Documents/thesis.docx",
    "Downloads/holiday.jpg",
    "Downloads/new-setup.exe",
    "AppData/Local/Temp/fresh.tmp",
    "AppData/Local/Google/Chrome/User Data/Default/Login Data",
    "AppData/Local/Google/Chrome/User Data/Default/History",
    "AppData/Local/Microsoft/Windows/Explorer/settings.db",
];

impl Fixture {
    pub fn junk(name: &str) -> Fixture {
        let f = Fixture::empty(name);
        let put = |rel: &str, len: usize, age: u64| write(&f.path(rel), &bytes(len as u64, len), age);
        let local = "AppData/Local";
        put(&format!("{local}/Temp/old.tmp"), 1000, 3 * DAY);
        put(&format!("{local}/Temp/sub/setup.log"), 500, 3 * DAY);
        put(&format!("{local}/Temp/fresh.tmp"), 50, 60);
        let chrome = format!("{local}/Google/Chrome/User Data/Default");
        put(&format!("{chrome}/Cache/Cache_Data/f_000001"), 2000, DAY);
        put(&format!("{chrome}/Login Data"), 100, 90 * DAY);
        put(&format!("{chrome}/History"), 100, 90 * DAY);
        put(&format!("{local}/Mozilla/Firefox/Profiles/x.default/cache2/ff_entry"), 300, DAY);
        put(&format!("{local}/Microsoft/Windows/Explorer/thumbcache_256.db"), 400, DAY);
        put(&format!("{local}/Microsoft/Windows/Explorer/settings.db"), 100, 90 * DAY);
        put(&format!("{local}/CrashDumps/app.dmp"), 600, DAY);
        put(&format!("{local}/D3DSCache/a/shader.bin"), 700, DAY);
        put(&format!("{local}/npm-cache/_cacache/pkg.tgz"), 800, DAY);
        put("Downloads/old-setup.exe", 900, 60 * DAY);
        put("Downloads/new-setup.exe", 900, DAY);
        put("Downloads/holiday.jpg", 900, 400 * DAY);
        put("Documents/thesis.docx", 900, 400 * DAY);
        f
    }
}

/// Files of the deep profile that must survive a full deep cleanup.
pub const DEEP_KEPT: [&str; 8] = [
    "code/web/package.json",
    "code/web/src/index.js",
    "code/active/package.json",
    "code/active/node_modules/lib.js",
    "code/notes/target/report.txt",
    "code/notes/build/plan.txt",
    "$Recycle.Bin/S-1-5-21/desktop.ini",
    "Documents/thesis.docx",
];

impl Fixture {
    /// `junk` plus what only the deep cleanup looks at.
    pub fn deep(name: &str) -> Fixture {
        let f = Fixture::junk(name);
        let put = |rel: &str, content: &[u8]| write(&f.path(rel), content, 90 * DAY);
        put("$Recycle.Bin/S-1-5-21/$RAAA/deleted.bin", &bytes(1, 1000));
        put("$Recycle.Bin/S-1-5-21/$IAAA", b"info");
        put("$Recycle.Bin/S-1-5-21/desktop.ini", b"ini");
        put(".cargo/registry/cache/crate.bin", &bytes(2, 100));
        put("AppData/Local/Pub/Cache/pkg.dart", b"x");
        put("Windows/SoftwareDistribution/Download/update.cab", b"cab");
        put("NVIDIA/driver.exe", b"nv");
        put("code/web/package.json", b"{}");
        put("code/web/src/index.js", b"js");
        put("code/web/node_modules/dep/index.js", b"dep");
        put("code/rust/target/CACHEDIR.TAG", b"Signature: 8a477f597d28d172789f06886806bc55");
        put("code/rust/target/release/app.exe", b"exe");
        // a project in use: the manifest was edited today
        write(&f.path("code/active/package.json"), b"{}", 60);
        put("code/active/node_modules/lib.js", b"lib");
        // folders with the same names that are not build output
        put("code/notes/target/report.txt", b"mine");
        put("code/notes/build/plan.txt", b"mine");
        // make the folders as old as their files
        for dir in ["code/web/node_modules/dep", "code/web/node_modules", "code/rust/target/release", "code/rust/target"] {
            age_dir(&f.path(dir), 90 * DAY);
        }
        f
    }
}

fn age_dir(path: &Path, age_secs: u64) {
    use std::os::windows::fs::OpenOptionsExt;
    const BACKUP_SEMANTICS: u32 = 0x0200_0000; // needed to open a directory
    let dir = fs::OpenOptions::new().write(true).custom_flags(BACKUP_SEMANTICS).open(path).unwrap();
    dir.set_modified(SystemTime::now() - Duration::from_secs(age_secs)).unwrap();
}
