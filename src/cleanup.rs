//! Disk cleanup. It works from an allow-list: only well known junk folders are looked at, so
//! documents, photos, settings, passwords and programs can never be picked up.

use crate::{
    discard::{self, Mode, Outcome},
    model::{FileEntry, Progress},
    scan,
};
mod projects;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime},
};

const DAY: u64 = 86_400;
/// Temporary files newer than this may belong to a running installer or program.
const TEMP_MIN_AGE: Duration = Duration::from_secs(DAY);
const INSTALLER_MIN_AGE: Duration = Duration::from_secs(30 * DAY);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Temp,
    BrowserCache,
    Thumbnails,
    CrashReports,
    ShaderCache,
    DevCache,
    Installers,
    // ---- deep cleanup ----
    RecycleBin,
    BuildFolders,
    PackageCache,
    WindowsUpdate,
    DriverFiles,
}

pub const KINDS: [Kind; 12] = [
    Kind::Temp,
    Kind::BrowserCache,
    Kind::Thumbnails,
    Kind::CrashReports,
    Kind::ShaderCache,
    Kind::DevCache,
    Kind::Installers,
    Kind::RecycleBin,
    Kind::BuildFolders,
    Kind::PackageCache,
    Kind::WindowsUpdate,
    Kind::DriverFiles,
];

impl Kind {
    pub fn title(self) -> &'static str {
        match self {
            Kind::Temp => "Arquivos temporários",
            Kind::BrowserCache => "Cache dos navegadores",
            Kind::Thumbnails => "Miniaturas e ícones",
            Kind::CrashReports => "Relatórios de erros",
            Kind::ShaderCache => "Cache de gráficos",
            Kind::DevCache => "Cache de desenvolvimento",
            Kind::Installers => "Instaladores antigos em Downloads",
            Kind::RecycleBin => "Esvaziar a Lixeira",
            Kind::BuildFolders => "Pastas de compilação de projetos parados",
            Kind::PackageCache => "Pacotes baixados (Cargo, Gradle, NuGet, Flutter, Yarn)",
            Kind::WindowsUpdate => "Sobras do Windows Update",
            Kind::DriverFiles => "Instaladores de drivers extraídos",
        }
    }

    /// Why it can be deleted and what happens afterwards (shown to the user).
    pub fn about(self) -> &'static str {
        match self {
            Kind::Temp => "Sobras de programas e instalações, com mais de 1 dia.",
            Kind::BrowserCache => "Chrome, Edge, Brave e Firefox baixam de novo. Senhas e histórico não são tocados.",
            Kind::Thumbnails => "O Windows recria as miniaturas quando você abrir as pastas.",
            Kind::CrashReports => "Registros de programas que travaram.",
            Kind::ShaderCache => "Recriado pelos jogos; o primeiro carregamento pode demorar um pouco mais.",
            Kind::DevCache => "Pacotes do npm, pip e NuGet: serão baixados de novo quando você compilar.",
            Kind::Installers => "Programas de instalação com mais de 30 dias. Confira antes: vão para a Lixeira.",
            Kind::RecycleBin => "Apaga de vez tudo o que está na Lixeira. Confira antes se não precisa de nada.",
            Kind::BuildFolders => "node_modules, target e build sem uso há 30 dias. O código fica; recompile quando precisar.",
            Kind::PackageCache => "Serão baixados de novo na próxima compilação (precisa de internet).",
            Kind::WindowsUpdate => "Atualizações já baixadas. Para apagar, abra o SpaceLens como administrador.",
            Kind::DriverFiles => "Pastas C:\\NVIDIA e C:\\AMD deixadas pelos instaladores de vídeo.",
        }
    }

    /// Only looked for when the user turns on the deep cleanup.
    pub fn is_deep(self) -> bool {
        matches!(self, Kind::RecycleBin | Kind::BuildFolders | Kind::PackageCache | Kind::WindowsUpdate | Kind::DriverFiles)
    }

    /// Safe kinds are pre-selected and deleted for good. The others need the user's choice.
    pub fn is_safe(self) -> bool {
        !matches!(self, Kind::DevCache | Kind::Installers) && !self.is_deep()
    }

    /// Caches are rebuilt on demand; personal downloads can be restored from the Recycle Bin.
    pub fn is_permanent(self) -> bool {
        self != Kind::Installers
    }
}

/// The folders of the current user that the cleanup may look at.
#[derive(Clone, Debug, Default)]
pub struct Places {
    local: Option<PathBuf>,
    windows: Option<PathBuf>,
    downloads: Option<PathBuf>,
    home: Option<PathBuf>,
    drives: Vec<PathBuf>,
}

impl Places {
    /// A fake user profile under `root` (tests).
    pub fn under(root: &Path) -> Places {
        Places {
            local: Some(root.join("AppData").join("Local")),
            windows: Some(root.join("Windows")),
            downloads: Some(root.join("Downloads")),
            home: Some(root.to_path_buf()),
            drives: vec![root.to_path_buf()],
        }
    }

    /// The real folders. A scripted run never touches them: it needs `SPACELENS_CLEAN_ROOT`.
    pub fn from_env() -> Places {
        if let Some(root) = std::env::var_os("SPACELENS_CLEAN_ROOT") {
            return Places::under(Path::new(&root));
        }
        if std::env::var_os("SPACELENS_SCRIPT").is_some() {
            return Places::default();
        }
        let dir = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        Places {
            local: dir("LOCALAPPDATA"),
            windows: dir("SystemRoot"),
            downloads: dir("USERPROFILE").map(|p| p.join("Downloads")),
            home: dir("USERPROFILE"),
            drives: (b'C'..=b'Z').map(|c| PathBuf::from(format!("{}:\\", c as char))).filter(|p| p.exists()).collect(),
        }
    }

    /// Folders whose whole content belongs to `kind`.
    fn folders(&self, kind: Kind) -> Vec<PathBuf> {
        let Some(local) = &self.local else { return vec![] };
        let under = |names: &[&str]| names.iter().map(|n| local.join(n)).collect::<Vec<_>>();
        match kind {
            Kind::Temp => {
                let mut v = under(&["Temp"]);
                v.extend(self.windows.iter().map(|w| w.join("Temp")));
                v
            }
            Kind::BrowserCache => {
                let chromium = ["Google/Chrome", "Microsoft/Edge", "BraveSoftware/Brave-Browser"];
                let mut v: Vec<PathBuf> = chromium
                    .iter()
                    .flat_map(|browser| subfolders(&local.join(browser).join("User Data")))
                    .flat_map(|profile| ["Cache", "Code Cache", "GPUCache"].map(|c| profile.join(c)))
                    .collect();
                v.extend(subfolders(&local.join("Mozilla/Firefox/Profiles")).into_iter().map(|p| p.join("cache2")));
                v
            }
            Kind::CrashReports => under(&["CrashDumps", "Microsoft/Windows/WER"]),
            Kind::ShaderCache => under(&["D3DSCache", "NVIDIA/DXCache", "NVIDIA/GLCache"]),
            Kind::DevCache => under(&["npm-cache/_cacache", "pip/cache", "NuGet/v3-cache"]),
            Kind::RecycleBin => self.drives.iter().map(|d| d.join("$Recycle.Bin")).collect(),
            Kind::PackageCache => {
                let home = self.home.iter().flat_map(|h| [".cargo/registry", ".gradle/caches", ".nuget/packages"].map(|p| h.join(p)));
                home.chain(under(&["Pub/Cache", "Yarn/Cache"])).collect()
            }
            Kind::WindowsUpdate => self.windows.iter().map(|w| w.join("SoftwareDistribution/Download")).collect(),
            Kind::DriverFiles => self.drives.iter().flat_map(|d| [d.join("NVIDIA"), d.join("AMD")]).collect(),
            Kind::BuildFolders => self.home.as_deref().map(projects::stale_outputs).unwrap_or_default(),
            Kind::Thumbnails | Kind::Installers => vec![],
        }
    }

    fn files(&self, kind: Kind, prog: &Arc<Progress>) -> Vec<FileEntry> {
        match kind {
            Kind::Thumbnails => self.local.iter().flat_map(|l| direct_files(&l.join("Microsoft/Windows/Explorer"))).filter(is_thumbnail_db).collect(),
            Kind::Installers => self
                .downloads
                .iter()
                .flat_map(|d| direct_files(d))
                .filter(|f| is_installer(&f.path) && older_than(f, INSTALLER_MIN_AGE))
                .collect(),
            _ => {
                // links and junctions are never followed: they could point at personal folders
                let roots: Vec<PathBuf> = self.folders(kind).into_iter().filter(|p| is_real_dir(p)).collect();
                let mut files = scan::scan(&roots, prog).map(|d| d.files).unwrap_or_default();
                if kind == Kind::RecycleBin {
                    files.retain(|f| f.path.file_name().is_some_and(|n| !n.eq_ignore_ascii_case("desktop.ini")));
                }
                if kind == Kind::Temp {
                    files.retain(|f| older_than(f, TEMP_MIN_AGE));
                }
                files
            }
        }
    }
}

fn is_real_dir(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
}

fn subfolders(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect()
}

/// Files directly inside `dir` (no recursion, no links).
fn direct_files(dir: &Path) -> Vec<FileEntry> {
    if !is_real_dir(dir) {
        return vec![];
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some(FileEntry { path: e.path(), size: m.len(), modified: m.modified().ok() })
        })
        .collect()
}

fn is_thumbnail_db(f: &FileEntry) -> bool {
    let name = f.path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    name.ends_with(".db") && (name.starts_with("thumbcache_") || name.starts_with("iconcache_"))
}

fn is_installer(path: &Path) -> bool {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .is_some_and(|e| matches!(e.as_str(), "exe" | "msi" | "msix" | "msixbundle"))
}

fn older_than(f: &FileEntry, age: Duration) -> bool {
    f.modified.and_then(|m| SystemTime::now().duration_since(m).ok()).is_some_and(|a| a >= age)
}

#[derive(Clone, Debug)]
pub struct Group {
    pub kind: Kind,
    /// Largest first.
    pub files: Vec<FileEntry>,
}

impl Group {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

/// Looks for junk. Kinds with nothing to clean are left out.
/// The build folders behind the files of [`Kind::BuildFolders`], heaviest first.
pub fn output_folders(files: &[FileEntry]) -> Vec<(PathBuf, u64)> {
    let mut totals = std::collections::HashMap::<PathBuf, u64>::new();
    for f in files {
        let is_output = |a: &&Path| a.file_name().is_some_and(|n| projects::is_output_name(&n.to_string_lossy().to_lowercase()));
        // the outermost match: node_modules folders nest inside each other
        if let Some(dir) = f.path.ancestors().skip(1).filter(is_output).last() {
            *totals.entry(dir.to_path_buf()).or_default() += f.size;
        }
    }
    let mut v: Vec<_> = totals.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v
}

pub fn find(places: &Places, deep: bool) -> Vec<Group> {
    let prog = Arc::new(Progress::default());
    KINDS
        .into_iter()
        .filter(|kind| deep || !kind.is_deep())
        .filter_map(|kind| {
            let mut files = places.files(kind, &prog);
            files.sort_by(|a, b| b.size.cmp(&a.size));
            (!files.is_empty()).then_some(Group { kind, files })
        })
        .collect()
}

/// Deletes the given groups. Files held by open programs are reported and left alone.
pub fn clean(groups: &[Group], mode: &Mode) -> Outcome {
    let paths = |permanent: bool| -> Vec<PathBuf> {
        groups
            .iter()
            .filter(|g| g.kind.is_permanent() == permanent)
            .flat_map(|g| g.files.iter().map(|f| f.path.clone()))
            .collect()
    };
    let mut outcome = discard::delete_permanently(&paths(true));
    let restorable = paths(false);
    if !restorable.is_empty() {
        let more = discard::discard(&restorable, mode);
        outcome.removed.extend(more.removed);
        outcome.failed.extend(more.failed);
    }
    prune_emptied(groups, &outcome);
    outcome
}

/// Removes folders the cleanup left empty (deleted items in the bin, build folders).
fn prune_emptied(groups: &[Group], outcome: &Outcome) {
    for g in groups.iter().filter(|g| matches!(g.kind, Kind::RecycleBin | Kind::BuildFolders)) {
        for f in g.files.iter().filter(|f| outcome.removed.contains(&f.path)) {
            for dir in f.path.ancestors().skip(1) {
                let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                // the per-user folder of the bin stays, and so does everything above a build folder
                let bin_owner = g.kind == Kind::RecycleBin && dir.parent().is_some_and(|p| name(p) == "$recycle.bin");
                let last = g.kind == Kind::BuildFolders && projects::is_output_name(&name(dir));
                if bin_owner || std::fs::remove_dir(dir).is_err() || last {
                    break;
                }
            }
        }
    }
}
