//! Motor de varredura: percorre pastas em paralelo, agrega estatísticas e
//! encontra duplicados (tamanho → hash parcial → hash completo, com BLAKE3).

use rayon::prelude::*;
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::Relaxed},
        mpsc::Sender,
        Arc,
    },
    time::{Duration, Instant, SystemTime},
};

pub const PHASE_SCAN: u8 = 1;
pub const PHASE_HASH: u8 = 2;

#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub hash_done: AtomicU64,
    pub hash_total: AtomicU64,
    pub phase: AtomicU8,
    pub cancel: AtomicBool,
}

#[derive(Clone)]
pub struct FileEntry {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

pub struct FolderEntry {
    pub path: PathBuf,
    pub size: u64,
    pub files: u64,
}

pub struct ExtStat {
    pub ext: String,
    pub size: u64,
    pub count: u64,
}

pub struct DupGroup {
    pub size: u64,
    pub files: Vec<FileEntry>,
}

impl DupGroup {
    pub fn wasted(&self) -> u64 {
        self.size * (self.files.len() as u64 - 1)
    }
}

#[derive(Default)]
pub struct ScanData {
    pub roots: Vec<PathBuf>,
    /// Ordenados do maior para o menor.
    pub files: Vec<FileEntry>,
    pub folders: Vec<FolderEntry>,
    pub exts: Vec<ExtStat>,
    pub total_size: u64,
    pub dir_count: u64,
    pub errors: u64,
    pub elapsed: Duration,
}

pub enum Msg {
    Scanned(Box<ScanData>),
    Dupes(Vec<DupGroup>),
    Cancelled,
}

/// Recalcula pastas e extensões a partir da lista de arquivos.
pub fn summarize(roots: Vec<PathBuf>, mut files: Vec<FileEntry>, dir_count: u64, errors: u64) -> ScanData {
    files.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    let total_size = files.iter().map(|f| f.size).sum();

    let mut folders: Vec<FolderEntry> = {
        let mut map: HashMap<&Path, (u64, u64)> = HashMap::new();
        for f in &files {
            for a in f.path.ancestors().skip(1) {
                let e = map.entry(a).or_default();
                e.0 += f.size;
                e.1 += 1;
                if roots.iter().any(|r| r == a) {
                    break;
                }
            }
        }
        map.into_iter()
            .filter(|(p, _)| !roots.iter().any(|r| r == *p))
            .map(|(p, (size, files))| FolderEntry { path: p.to_path_buf(), size, files })
            .collect()
    };
    folders.sort_unstable_by(|a, b| b.size.cmp(&a.size));
    folders.truncate(2000);

    let mut emap: HashMap<String, (u64, u64)> = HashMap::new();
    for f in &files {
        let ext = f
            .path
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let e = emap.entry(ext).or_default();
        e.0 += f.size;
        e.1 += 1;
    }
    let mut exts: Vec<ExtStat> = emap
        .into_iter()
        .map(|(ext, (size, count))| ExtStat { ext, size, count })
        .collect();
    exts.sort_unstable_by(|a, b| b.size.cmp(&a.size));

    ScanData { roots, files, folders, exts, total_size, dir_count, errors, elapsed: Duration::ZERO }
}

pub fn run(roots: Vec<PathBuf>, min_dup: u64, prog: Arc<Progress>, tx: Sender<Msg>, on_msg: impl Fn() + Send) {
    let start = Instant::now();
    prog.phase.store(PHASE_SCAN, Relaxed);

    let mut files = Vec::new();
    let (mut dirs, mut errors) = (0u64, 0u64);
    let walk = roots.iter().flat_map(|r| jwalk::WalkDir::new(r).skip_hidden(false).follow_links(false));
    for entry in walk {
        if prog.cancel.load(Relaxed) {
            let _ = tx.send(Msg::Cancelled);
            on_msg();
            return;
        }
        match entry {
            Ok(e) => {
                let ft = e.file_type();
                if ft.is_dir() {
                    dirs += 1;
                } else if ft.is_file() {
                    match e.metadata() {
                        Ok(m) => {
                            prog.files.fetch_add(1, Relaxed);
                            prog.bytes.fetch_add(m.len(), Relaxed);
                            files.push(FileEntry { path: e.path(), size: m.len(), modified: m.modified().ok() });
                        }
                        Err(_) => errors += 1,
                    }
                }
            }
            Err(_) => errors += 1,
        }
    }

    let mut data = summarize(roots, files, dirs, errors);
    data.elapsed = start.elapsed();
    let cands = candidates(&data.files, min_dup);
    let _ = tx.send(Msg::Scanned(Box::new(data)));
    on_msg();

    // ---- duplicados ----
    prog.phase.store(PHASE_HASH, Relaxed);
    let groups = find_dupes(cands, &prog);
    if prog.cancel.load(Relaxed) {
        let _ = tx.send(Msg::Cancelled);
    } else {
        let _ = tx.send(Msg::Dupes(groups));
    }
    on_msg();
}

/// Grupos de arquivos com o mesmo tamanho (candidatos a duplicados).
fn candidates(files: &[FileEntry], min: u64) -> Vec<Vec<FileEntry>> {
    let mut by_size: HashMap<u64, Vec<&FileEntry>> = HashMap::new();
    for f in files.iter().filter(|f| f.size >= min.max(1)) {
        by_size.entry(f.size).or_default().push(f);
    }
    by_size
        .into_values()
        .filter(|v| v.len() > 1)
        .map(|v| v.into_iter().cloned().collect())
        .collect()
}

const PARTIAL: u64 = 64 * 1024;

fn hash_file(path: &Path, limit: u64) -> Option<blake3::Hash> {
    let mut f = File::open(path).ok()?.take(limit);
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.finalize())
}

/// Agrupa por hash dentro de cada grupo de mesmo tamanho; mantém só grupos > 1.
fn split_by_hash(groups: Vec<Vec<FileEntry>>, limit: u64, prog: &Progress) -> Vec<Vec<FileEntry>> {
    groups
        .into_par_iter()
        .flat_map_iter(|g| {
            let hashed: Vec<(Option<blake3::Hash>, FileEntry)> = g
                .into_iter()
                .map(|f| {
                    let h = if prog.cancel.load(Relaxed) { None } else { hash_file(&f.path, limit) };
                    prog.hash_done.fetch_add(1, Relaxed);
                    (h, f)
                })
                .collect();
            let mut m: HashMap<blake3::Hash, Vec<FileEntry>> = HashMap::new();
            for (h, f) in hashed {
                if let Some(h) = h {
                    m.entry(h).or_default().push(f);
                }
            }
            m.into_values().filter(|v| v.len() > 1).collect::<Vec<_>>()
        })
        .collect()
}

fn find_dupes(cands: Vec<Vec<FileEntry>>, prog: &Progress) -> Vec<DupGroup> {
    let n: usize = cands.iter().map(|g| g.len()).sum();
    prog.hash_total.store(n as u64, Relaxed);
    prog.hash_done.store(0, Relaxed);

    let stage1 = split_by_hash(cands, PARTIAL, prog);

    // Arquivos ≤ 64 KB já foram lidos por inteiro.
    let (done, big): (Vec<_>, Vec<_>) = stage1.into_iter().partition(|g| g[0].size <= PARTIAL);
    prog.hash_total.fetch_add(big.iter().map(|g| g.len() as u64).sum::<u64>(), Relaxed);
    let stage2 = split_by_hash(big, u64::MAX, prog);

    let mut out: Vec<DupGroup> = done
        .into_iter()
        .chain(stage2)
        .map(|mut files| {
            files.sort_by_key(|f| f.modified); // mais antigo primeiro
            DupGroup { size: files[0].size, files }
        })
        .collect();
    out.sort_unstable_by(|a, b| b.wasted().cmp(&a.wasted()));
    out
}
