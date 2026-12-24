//! Scripted button presses for the end-to-end tests.
//!
//! `SPACELENS_SCRIPT="wait:scan,view:largest,search:video,select:0,trash,confirm,exit"` makes the
//! real app run one step every few frames. After each step it appends a `key=value` state line
//! to the file named by `SPACELENS_LOG`, which is what the tests assert on.
//!
//! Steps: `wait:scan` `wait:dupes` · `view:overview|largest|folders|dupes|old` · `search:TEXT`
//! `size:N` `years:N` · `select:N` `group:N` `extras` `clear` · `trash` `ack` `confirm` `cancel` `permanent` `keep` ·
//! `deep` `all` `toggle:N` `clean` `clean-ok` `clean-cancel` · `scan:PATH|PATH` `rescan` `cancel-scan` · `snapshot` `exit`.

use super::*;
use std::{collections::VecDeque, io::Write};

/// Frames to wait between two steps (lets the UI settle like a real user would).
const STEP_FRAMES: u32 = 4;

#[derive(Default)]
pub struct Script {
    steps: VecDeque<String>,
    log: Option<PathBuf>,
    cooldown: u32,
    done: bool,
    number: usize,
}

impl Script {
    pub fn from_env() -> Self {
        let steps = std::env::var("SPACELENS_SCRIPT").unwrap_or_default();
        Self {
            steps: steps.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect(),
            log: std::env::var_os("SPACELENS_LOG").map(PathBuf::from),
            done: std::env::var_os("SPACELENS_SCRIPT").is_none(),
            ..Self::default()
        }
    }

    fn write(&self, line: &str) {
        if let Some(path) = &self.log {
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
                let _ = writeln!(f, "{line}");
            }
        }
    }
}

impl App {
    /// Runs the next scripted step, if any. Called once per frame.
    pub(super) fn run_script(&mut self, ctx: &egui::Context) {
        if self.script.done {
            return;
        }
        if self.script.cooldown > 0 {
            self.script.cooldown -= 1;
            ctx.request_repaint(); // keep frames coming: egui sleeps when nothing happens
            return;
        }
        let Some(step) = self.script.steps.front().cloned() else {
            self.script.done = true;
            self.script.write("script done");
            return;
        };
        let (name, arg) = step.split_once(':').unwrap_or((step.as_str(), ""));
        let blocked = match (name, arg) {
            ("wait", "scan") => self.data.is_none(),
            ("wait", "dupes") => !self.dupes_ready,
            ("wait", "idle") => self.running,
            ("wait", "clean") => self.cleanup.busy() || self.cleanup.groups.is_none(),
            _ => false,
        };
        if blocked {
            ctx.request_repaint_after(Duration::from_millis(30));
            return;
        }
        self.script.steps.pop_front();
        self.apply_step(ctx, name, arg);
        self.refresh_cache();
        self.script.number += 1;
        let line = format!("step {} {step} | {}", self.script.number, self.state_line());
        self.script.write(&line);
        self.script.cooldown = STEP_FRAMES;
        ctx.request_repaint();
    }

    fn apply_step(&mut self, ctx: &egui::Context, name: &str, arg: &str) {
        let n: usize = arg.parse().unwrap_or(0);
        match name {
            "view" => {
                self.view = match arg {
                    "largest" => View::Largest,
                    "folders" => View::Folders,
                    "dupes" => View::Dupes,
                    "clean" => View::Cleanup,
                    "old" => View::Old,
                    _ => View::Overview,
                }
            }
            "search" => self.search = arg.to_string(),
            "size" => self.size_idx = n.min(SIZES.len() - 1),
            "years" => self.years = n.clamp(1, 10) as u32,
            "select" => {
                if let Some((path, size)) = self.visible_files().get(n).cloned() {
                    if self.selected.remove(&path).is_none() {
                        self.selected.insert(path, size);
                    }
                }
            }
            "group" => {
                if let Some(g) = self.dupes.get(n) {
                    self.selected.extend(g.files.iter().skip(1).map(|f| (f.path.clone(), f.size)));
                }
            }
            "extras" => self.select_all_extras(),
            "clear" => self.selected.clear(),
            "trash" => self.open_confirm(),
            "ack" => {
                if let Some(p) = &mut self.pending {
                    p.acknowledged = true;
                }
            }
            "confirm" => self.confirm_removal(),
            "cancel" => self.pending = None,
            "permanent" => self.delete_too_large(),
            "keep" => self.too_large.clear(),
            "deep" => {
                self.cleanup.deep = !self.cleanup.deep;
                self.analyze_junk(ctx);
            }
            "all" => self.cleanup.choose_all(),
            "toggle" => {
                if let Some(&kind) = spacelens::cleanup::KINDS.get(n) {
                    self.cleanup.toggle(kind);
                }
            }
            "clean" => self.cleanup.confirm = self.cleanup.chosen_bytes() > 0,
            "clean-ok" => self.run_cleanup(ctx),
            "clean-cancel" => self.cleanup.confirm = false,
            "scan" => {
                let roots: Vec<PathBuf> = arg.split('|').filter(|s| !s.is_empty()).map(PathBuf::from).collect();
                self.start(ctx, roots);
            }
            "rescan" => self.start(ctx, self.roots.clone()),
            "cancel-scan" => self.prog.cancel.store(true, Relaxed),
            "exit" => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            _ => {}
        }
    }

    /// Paths of the rows currently on screen in the active list.
    fn visible_files(&self) -> Vec<(PathBuf, u64)> {
        let Some(data) = &self.data else { return vec![] };
        match self.view {
            View::Largest | View::Old => self.cache.iter().map(|&i| (data.files[i].path.clone(), data.files[i].size)).collect(),
            View::Dupes => self
                .dupes
                .iter()
                .take(MAX_GROUPS)
                .flat_map(|g| g.files.iter().map(|f| (f.path.clone(), f.size)))
                .collect(),
            _ => vec![],
        }
    }

    /// One line of `key=value` pairs describing everything the tests care about.
    fn state_line(&self) -> String {
        let (files, total, dirs, folders, errors) = self.data.as_ref().map_or((0, 0, 0, 0, 0), |d| {
            (d.files.len(), d.total_size, d.dir_count, d.folders.len(), d.errors)
        });
        let rows = match self.view {
            View::Largest | View::Old => self.cache.len(),
            View::Folders => folders,
            View::Dupes => self.dupes.len(),
            View::Overview => 0,
            View::Cleanup => self.cleanup.groups.as_ref().map_or(0, Vec::len),
        };
        let first = self.visible_files().first().and_then(|(p, _)| p.file_name().map(|n| n.to_string_lossy().into_owned()));
        let msg = self.message.as_ref().map_or(String::new(), |(m, _)| m.clone());
        let wasted: u64 = self.dupes.iter().map(DupGroup::wasted).sum();
        let top_ext = self.data.as_ref().and_then(|d| d.exts.first()).map(|e| e.ext.clone()).unwrap_or_default();
        let top_folder = self
            .data
            .as_ref()
            .and_then(|d| d.folders.first())
            .and_then(|f| f.path.file_name().map(|n| n.to_string_lossy().into_owned()))
            .unwrap_or_default();
        let kv = [
            ("view", format!("{:?}", self.view).to_lowercase()),
            ("rows", rows.to_string()),
            ("first", first.unwrap_or_default()),
            ("selected", self.selected.len().to_string()),
            ("selected_bytes", self.selected_size().to_string()),
            ("files", files.to_string()),
            ("total", total.to_string()),
            ("dirs", dirs.to_string()),
            ("errors", errors.to_string()),
            ("groups", self.dupes.len().to_string()),
            ("wasted", wasted.to_string()),
            ("dupes_ready", self.dupes_ready.to_string()),
            ("running", self.running.to_string()),
            ("confirm", self.pending.is_some().to_string()),
            ("risks", self.pending.as_ref().map_or(0, |p| p.risks.len()).to_string()),
            (
                "critical",
                self.pending
                    .as_ref()
                    .map_or(0, |p| p.risks.iter().filter(|r| r.1.level == Level::Critical).count())
                    .to_string(),
            ),
            ("too_large", self.too_large.len().to_string()),
            ("roots", self.roots.len().to_string()),
            ("top_ext", top_ext),
            ("top_folder", top_folder),
            ("clean_bytes", self.cleanup.chosen_bytes().to_string()),
            ("clean_kinds", self.cleanup.chosen.len().to_string()),
            ("deep", self.cleanup.deep.to_string()),
            ("clean_confirm", self.cleanup.confirm.to_string()),
            ("msg", msg),
        ];
        kv.iter().map(|(k, v)| format!("{k}={}", v.replace(' ', "_"))).collect::<Vec<_>>().join(" ")
    }
}
