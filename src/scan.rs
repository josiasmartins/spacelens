//! Motor de varredura: percorre pastas em paralelo, agrega estatísticas e
//! encontra duplicados (tamanho → hash parcial → hash completo, com BLAKE3).

use rayon::prelude::*;
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Mutex,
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

    let (files, dirs, errors) = walk(&roots, &prog);
    if prog.cancel.load(Relaxed) {
        let _ = tx.send(Msg::Cancelled);
        on_msg();
        return;
    }

    let mut data = summarize(roots, files, dirs, errors);
    data.elapsed = start.elapsed();
    let cands = candidates(&data.files, min_dup);
    let _ = tx.send(Msg::Scanned(Box::new(data)));
    on_msg();

    // ---- duplicados ----
    prog.phase.store(PHASE_HASH, Relaxed);
    let threads = (std::thread::available_parallelism().map_or(4, |n| n.get()) * 2).max(8);
    let groups = match rayon::ThreadPoolBuilder::new().num_threads(threads).build() {
        Ok(pool) => pool.install(|| find_dupes(cands, &prog)),
        Err(_) => find_dupes(cands, &prog),
    };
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
/// Hash de uma amostra do meio e do fim (descarta quase todos os falsos
/// candidatos grandes sem precisar ler o arquivo inteiro).
fn sample_hash(path: &Path, size: u64) -> Option<blake3::Hash> {
    use std::io::{Seek, SeekFrom};
    let mut f = File::open(path).ok()?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; PARTIAL as usize];
    for off in [size / 2, size.saturating_sub(PARTIAL)] {
        f.seek(SeekFrom::Start(off)).ok()?;
        let n = f.read(&mut buf).ok()?;
        h.update(&buf[..n]);
    }
    Some(h.finalize())
}

/// Reagrupa por hash (todos os arquivos em paralelo); mantém só grupos > 1.
fn split_by_hash(
    groups: Vec<Vec<FileEntry>>,
    prog: &Progress,
    hash: impl Fn(&FileEntry) -> Option<blake3::Hash> + Sync,
) -> Vec<Vec<FileEntry>> {
    let flat: Vec<(usize, FileEntry)> =
        groups.into_iter().enumerate().flat_map(|(i, g)| g.into_iter().map(move |f| (i, f))).collect();
    let hashed: Vec<(usize, Option<blake3::Hash>, FileEntry)> = flat
        .into_par_iter()
        .map(|(i, f)| {
            let h = if prog.cancel.load(Relaxed) { None } else { hash(&f) };
            prog.hash_done.fetch_add(1, Relaxed);
            (i, h, f)
        })
        .collect();
    let mut m: HashMap<(usize, blake3::Hash), Vec<FileEntry>> = HashMap::new();
    for (i, h, f) in hashed {
        if let Some(h) = h {
            m.entry((i, h)).or_default().push(f);
        }
    }
    m.into_values().filter(|v| v.len() > 1).collect()
}

fn count(g: &[Vec<FileEntry>]) -> u64 {
    g.iter().map(|v| v.len() as u64).sum()
}

fn find_dupes(cands: Vec<Vec<FileEntry>>, prog: &Progress) -> Vec<DupGroup> {
    prog.hash_total.store(count(&cands), Relaxed);
    prog.hash_done.store(0, Relaxed);

    // 1) primeiros 64 KB
    let s1 = split_by_hash(cands, prog, |f| hash_file(&f.path, PARTIAL));
    // Arquivos ≤ 64 KB já foram lidos por inteiro.
    let (done, big): (Vec<_>, Vec<_>) = s1.into_iter().partition(|g| g[0].size <= PARTIAL);

    // 2) amostra do meio/fim (só para arquivos > 1 MB)
    prog.hash_total.fetch_add(count(&big), Relaxed);
    let (large, mid): (Vec<_>, Vec<_>) = big.into_iter().partition(|g| g[0].size > 1 << 20);
    let large = split_by_hash(large, prog, |f| sample_hash(&f.path, f.size));
    let rest: Vec<_> = mid.into_iter().chain(large).collect();

    // 3) hash completo só dos que ainda parecem iguais
    prog.hash_total.fetch_add(count(&rest), Relaxed);
    let s3 = split_by_hash(rest, prog, |f| hash_file(&f.path, u64::MAX));

    let mut out: Vec<DupGroup> = done
        .into_iter()
        .chain(s3)
        .map(|mut files| {
            files.sort_by_key(|f| f.modified); // mais antigo primeiro
            DupGroup { size: files[0].size, files }
        })
        .collect();
    out.sort_unstable_by(|a, b| b.wasted().cmp(&a.wasted()));
    out
}

// ───────────────────── varredura paralela própria ─────────────────────
// No Windows, `read_dir` já devolve tamanho e data junto com o nome (sem
// abrir cada arquivo), então este percorredor é bem mais rápido que usar
// um `stat` por arquivo. Subpastas viram tarefas num pool dedicado.

struct Ctx {
    out: Mutex<Vec<Vec<FileEntry>>>,
    dirs: AtomicU64,
    errors: AtomicU64,
    prog: Arc<Progress>,
}

fn walk(roots: &[PathBuf], prog: &Arc<Progress>) -> (Vec<FileEntry>, u64, u64) {
    let ctx = Ctx {
        out: Mutex::new(Vec::new()),
        dirs: AtomicU64::new(0),
        errors: AtomicU64::new(0),
        prog: prog.clone(),
    };
    let threads = (std::thread::available_parallelism().map_or(4, |n| n.get()) * 2).max(8);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().expect("pool");
    pool.scope(|s| {
        for r in roots {
            let r = r.clone();
            let c = &ctx;
            s.spawn(move |s| visit(s, r, c));
        }
    });
    let chunks = ctx.out.into_inner().unwrap_or_default();
    let mut files = Vec::with_capacity(chunks.iter().map(Vec::len).sum());
    for c in chunks {
        files.extend(c);
    }
    (files, ctx.dirs.load(Relaxed), ctx.errors.load(Relaxed))
}

fn visit<'s>(s: &rayon::Scope<'s>, dir: PathBuf, c: &'s Ctx) {
    if c.prog.cancel.load(Relaxed) {
        return;
    }
    c.dirs.fetch_add(1, Relaxed);
    let Ok(rd) = std::fs::read_dir(&dir) else {
        c.errors.fetch_add(1, Relaxed);
        return;
    };
    let mut local = Vec::new();
    let mut bytes = 0u64;
    for e in rd {
        let Ok(e) = e else {
            c.errors.fetch_add(1, Relaxed);
            continue;
        };
        let Ok(ft) = e.file_type() else {
            c.errors.fetch_add(1, Relaxed);
            continue;
        };
        if ft.is_symlink() {
            continue; // links e junções: evita ciclos e contagem dupla
        }
        if ft.is_dir() {
            let p = e.path();
            s.spawn(move |s| visit(s, p, c));
        } else if ft.is_file() {
            match e.metadata() {
                Ok(m) => {
                    bytes += m.len();
                    local.push(FileEntry { path: e.path(), size: m.len(), modified: m.modified().ok() });
                }
                Err(_) => {
                    c.errors.fetch_add(1, Relaxed);
                }
            }
        }
    }
    if !local.is_empty() {
        c.prog.files.fetch_add(local.len() as u64, Relaxed);
        c.prog.bytes.fetch_add(bytes, Relaxed);
        c.out.lock().unwrap().push(local);
    }
}
