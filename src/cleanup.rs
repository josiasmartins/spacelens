//! Disk cleanup. It works from an allow-list: only well known junk folders are looked at, so
//! documents, photos, settings, passwords and programs can never be picked up.

use crate::{
    discard::{self, Mode, Outcome},
    model::{FileEntry, Progress},
    scan,
};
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
}

pub const KINDS: [Kind; 7] = [
    Kind::Temp,
    Kind::BrowserCache,
    Kind::Thumbnails,
    Kind::CrashReports,
    Kind::ShaderCache,
    Kind::DevCache,
    Kind::Installers,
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
        }
    }

    /// Safe kinds are pre-selected and deleted for good. The others need the user's choice.
    pub fn is_safe(self) -> bool {
        !matches!(self, Kind::DevCache | Kind::Installers)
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
}

impl Places {
    /// A fake user profile under `root` (tests).
    pub fn under(root: &Path) -> Places {
        Places {
            local: Some(root.join("AppData").join("Local")),
            windows: Some(root.join("Windows")),
            downloads: Some(root.join("Downloads")),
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
pub fn find(places: &Places) -> Vec<Group> {
    let prog = Arc::new(Progress::default());
    KINDS
        .into_iter()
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
    outcome
}
