//! The egui application: state, event loop and screens.

mod chrome;
mod cleanup;
mod dialogs;
mod dupes;
mod lists;
mod removal;
mod screens;
mod script;
mod widgets;

use crate::theme::{self, *};
use eframe::egui::{self, vec2, Align, Color32, Layout, Rect, RichText, Sense, Stroke, Ui};
use spacelens::{
    discard::{self, Failure, Mode},
    format::*,
    protect::{self, Level, Risk},
    scan, DupGroup, FileEntry, Msg, Progress, ScanData,
};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{atomic::Ordering::Relaxed, mpsc, Arc},
    time::{Duration, SystemTime},
};
use widgets::*;

pub const APP_NAME: &str = "SpaceLens";
/// Size filters offered in the file lists (label, minimum bytes).
const SIZES: [(&str, u64); 5] = [
    ("Qualquer tamanho", 0),
    ("≥ 1 MB", 1 << 20),
    ("≥ 10 MB", 10 << 20),
    ("≥ 100 MB", 100 << 20),
    ("≥ 1 GB", 1 << 30),
];
/// Smallest file considered when looking for duplicates (label, minimum bytes).
const DUP_MIN: [(&str, u64); 4] =
    [("≥ 1 KB", 1 << 10), ("≥ 100 KB", 100 << 10), ("≥ 1 MB", 1 << 20), ("≥ 10 MB", 10 << 20)];
/// Rows kept in the filtered lists, and duplicate groups drawn at once.
const MAX_ROWS: usize = 5000;
const MAX_GROUPS: usize = 150;

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum View {
    Overview,
    Largest,
    Folders,
    Dupes,
    Old,
    Cleanup,
}

pub struct App {
    roots: Vec<PathBuf>,
    drives: Vec<PathBuf>,
    rx: Option<mpsc::Receiver<Msg>>,
    prog: Arc<Progress>,
    running: bool,
    data: Option<ScanData>,
    dupes: Vec<DupGroup>,
    dupes_ready: bool,
    view: View,
    search: String,
    size_idx: usize,
    dup_idx: usize,
    years: u32,
    /// Selected files and their sizes.
    selected: HashMap<PathBuf, u64>,
    pending: Option<removal::Pending>,
    /// Files the Recycle Bin refused for their size, waiting for the user to decide.
    too_large: Vec<(PathBuf, u64)>,
    /// Everything removed since the last scan started (duplicates may arrive later).
    removed: HashSet<PathBuf>,
    system_root: Option<PathBuf>,
    /// Last status line shown under the title (text, success?).
    message: Option<(String, bool)>,
    /// Key of the filters the cached list was built for, and the cached row indices into `data.files`.
    cache_key: String,
    cache: Vec<usize>,
    discard_mode: Mode,
    cleanup: cleanup::Cleanup,
    script: script::Script,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let drives = (b'C'..=b'Z')
            .map(|c| PathBuf::from(format!("{}:\\", c as char)))
            .filter(|p| p.exists())
            .collect();
        let max = std::env::var("SPACELENS_TRASH_MAX_BYTES").ok().and_then(|v| v.parse().ok());
        let discard_mode = match (std::env::var_os("SPACELENS_TRASH_DIR"), max) {
            (Some(d), Some(max)) => Mode::MoveToLimited(d.into(), max),
            (Some(d), None) => Mode::MoveTo(d.into()),
            (None, _) => Mode::RecycleBin,
        };
        let dup_idx = std::env::var("SPACELENS_DUP_MIN").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
        Self {
            roots: vec![],
            drives,
            rx: None,
            prog: Arc::default(),
            running: false,
            data: None,
            dupes: vec![],
            dupes_ready: false,
            view: View::Overview,
            search: String::new(),
            size_idx: 0,
            dup_idx: dup_idx.min(DUP_MIN.len() - 1),
            years: 2,
            selected: HashMap::new(),
            pending: None,
            too_large: vec![],
            removed: HashSet::new(),
            system_root: std::env::var_os("SPACELENS_SYSTEM_ROOT").map(PathBuf::from),
            message: None,
            cache_key: String::new(),
            cache: vec![],
            discard_mode,
            cleanup: cleanup::Cleanup::new(),
            script: script::Script::from_env(),
        }
    }

    /// Starts (or restarts) an analysis of `roots` on a background thread.
    pub fn start(&mut self, ctx: &egui::Context, roots: Vec<PathBuf>) {
        self.prog.cancel.store(true, Relaxed); // stop the previous scan, if any
        self.prog = Arc::default();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.running = true;
        self.data = None;
        self.dupes.clear();
        self.dupes_ready = false;
        self.selected.clear();
        self.pending = None;
        self.too_large.clear();
        self.removed.clear();
        self.cache_key.clear();
        self.message = None;
        self.view = View::Overview;
        self.roots = roots.clone();
        let (prog, min, ctx) = (self.prog.clone(), DUP_MIN[self.dup_idx].1, ctx.clone());
        std::thread::spawn(move || scan::run(roots, min, prog, tx, move || ctx.request_repaint()));
    }

    fn pick_folder(&mut self, ctx: &egui::Context) {
        if let Some(p) = rfd::FileDialog::new().set_title("Escolha a pasta ou disco para analisar").pick_folder() {
            self.start(ctx, vec![p]);
        }
    }

    /// Receives what the scan thread has produced so far.
    fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        while let Ok(msg) = rx.try_recv() {
            match msg {
                Msg::Scanned(data) => self.data = Some(*data),
                Msg::Dupes(mut groups) => {
                    // files deleted while the search was running must not come back
                    for g in &mut groups {
                        g.files.retain(|f| !self.removed.contains(&f.path));
                    }
                    groups.retain(|g| g.files.len() > 1);
                    self.dupes = groups;
                    self.dupes_ready = true;
                    self.running = false;
                }
                Msg::Cancelled => {
                    self.running = false;
                    self.message = Some(("Análise cancelada.".into(), false));
                }
            }
        }
    }

    /// Rebuilds the filtered list (indices into `data.files`) when a filter changed.
    fn refresh_cache(&mut self) {
        let Some(data) = &self.data else { return };
        let key = format!("{:?}|{}|{}|{}", self.view, self.search, self.size_idx, self.years);
        if key == self.cache_key {
            return;
        }
        let query = self.search.to_lowercase();
        let min = SIZES[self.size_idx].1;
        let cutoff = SystemTime::now() - Duration::from_secs(self.years as u64 * 365 * 86400);
        let only_old = self.view == View::Old;
        self.cache = data
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.size >= min)
            .filter(|(_, f)| !only_old || f.modified.is_some_and(|m| m < cutoff))
            .filter(|(_, f)| query.is_empty() || f.path.to_string_lossy().to_lowercase().contains(&query))
            .map(|(i, _)| i)
            .take(MAX_ROWS)
            .collect();
        self.cache_key = key;
    }

    fn selected_size(&self) -> u64 {
        self.selected.values().sum()
    }

    /// Selects every copy but the oldest in each duplicate group.
    fn select_all_extras(&mut self) {
        for g in &self.dupes {
            self.selected.extend(g.files.iter().skip(1).map(|f| (f.path.clone(), f.size)));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll();
        if self.running {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) {
            let dir = if path.is_dir() { Some(path) } else { path.parent().map(|p| p.to_path_buf()) };
            if let Some(dir) = dir {
                self.start(&ctx, vec![dir]);
            }
        }
        self.poll_cleanup(&ctx);
        self.run_script(&ctx);
        self.refresh_cache();

        let nav = egui::Frame::new().fill(PANEL).inner_margin(14);
        egui::Panel::left("nav").exact_size(220.0).frame(nav).show(ui, |ui| self.sidebar(ui));
        let top = egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(24, 14));
        egui::Panel::top("top").frame(top).show(ui, |ui| self.topbar(ui, &ctx));
        if !self.selected.is_empty() && self.view != View::Cleanup {
            let bar = egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, BORDER)).inner_margin(egui::Margin::symmetric(24, 12));
            egui::Panel::bottom("actions").frame(bar).show(ui, |ui| self.action_bar(ui));
        }
        let body = egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(24, 8));
        egui::CentralPanel::default().frame(body).show(ui, |ui| {
            if self.view == View::Cleanup {
                self.cleanup_view(ui);
            } else if self.data.is_some() {
                self.content(ui);
            } else if self.running {
                self.progress_screen(ui);
            } else {
                self.welcome(ui, &ctx);
            }
        });
        self.confirm_dialog(&ctx);
        self.too_large_dialog(&ctx);
        self.cleanup_dialog(&ctx);
    }
}
