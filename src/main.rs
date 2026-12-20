#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod scan;
mod theme;

use eframe::egui::{self, vec2, Align, Color32, Layout, Rect, RichText, Sense, Stroke, Ui};
use scan::{DupGroup, FileEntry, Msg, Progress, ScanData};
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{atomic::Ordering::Relaxed, mpsc, Arc},
    time::{Duration, SystemTime},
};
use theme::*;

const APP: &str = "SpaceLens";
const SIZES: [(&str, u64); 5] = [
    ("Qualquer tamanho", 0),
    ("≥ 1 MB", 1 << 20),
    ("≥ 10 MB", 10 << 20),
    ("≥ 100 MB", 100 << 20),
    ("≥ 1 GB", 1 << 30),
];
const DUP_MIN: [(&str, u64); 4] = [("≥ 1 KB", 1 << 10), ("≥ 100 KB", 100 << 10), ("≥ 1 MB", 1 << 20), ("≥ 10 MB", 10 << 20)];
const MAX_ROWS: usize = 5000;
const MAX_GROUPS: usize = 150;

#[derive(PartialEq, Clone, Copy)]
enum View {
    Overview,
    Largest,
    Folders,
    Dupes,
    Old,
}

struct App {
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
    selected: HashSet<PathBuf>,
    confirm: bool,
    message: Option<(String, bool)>,
    cache_key: String,
    cache: Vec<usize>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let drives = (b'C'..=b'Z')
            .map(|c| PathBuf::from(format!("{}:\\", c as char)))
            .filter(|p| p.exists())
            .collect();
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
            dup_idx: 1,
            years: 2,
            selected: HashSet::new(),
            confirm: false,
            message: None,
            cache_key: String::new(),
            cache: vec![],
        }
    }

    fn start(&mut self, ctx: &egui::Context, roots: Vec<PathBuf>) {
        self.prog.cancel.store(true, Relaxed); // encerra varredura anterior, se houver
        self.prog = Arc::default();
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.running = true;
        self.data = None;
        self.dupes.clear();
        self.dupes_ready = false;
        self.selected.clear();
        self.cache_key.clear();
        self.message = None;
        self.view = View::Overview;
        self.roots = roots.clone();
        let (prog, min, c) = (self.prog.clone(), DUP_MIN[self.dup_idx].1, ctx.clone());
        std::thread::spawn(move || scan::run(roots, min, prog, tx, move || c.request_repaint()));
    }

    fn pick_folder(&mut self, ctx: &egui::Context) {
        if let Some(p) = rfd::FileDialog::new().set_title("Escolha a pasta ou disco para analisar").pick_folder() {
            self.start(ctx, vec![p]);
        }
    }

    fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        while let Ok(m) = rx.try_recv() {
            match m {
                Msg::Scanned(d) => self.data = Some(*d),
                Msg::Dupes(g) => {
                    self.dupes = g;
                    self.dupes_ready = true;
                    self.running = false;
                }
                Msg::Cancelled => self.running = false,
            }
        }
    }

    /// Recalcula a lista filtrada (índices em data.files) quando os filtros mudam.
    fn refresh_cache(&mut self) {
        let Some(data) = &self.data else { return };
        let key = format!("{}|{}|{}|{}", self.view as u8, self.search, self.size_idx, self.years);
        if key == self.cache_key {
            return;
        }
        let q = self.search.to_lowercase();
        let min = SIZES[self.size_idx].1;
        let cutoff = SystemTime::now() - Duration::from_secs(self.years as u64 * 365 * 86400);
        let old = self.view == View::Old;
        self.cache = data
            .files
            .iter()
            .enumerate()
            .filter(|(_, f)| f.size >= min)
            .filter(|(_, f)| !old || f.modified.is_some_and(|m| m < cutoff))
            .filter(|(_, f)| q.is_empty() || f.path.to_string_lossy().to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .take(MAX_ROWS)
            .collect();
        self.cache_key = key;
    }

    fn selected_size(&self) -> u64 {
        let Some(d) = &self.data else { return 0 };
        d.files.iter().filter(|f| self.selected.contains(&f.path)).map(|f| f.size).sum()
    }

    fn delete_selected(&mut self) {
        let paths: Vec<PathBuf> = self.selected.drain().collect();
        let n = paths.len();
        let res = trash::delete_all(&paths);
        let gone: HashSet<&PathBuf> = paths.iter().filter(|p| !p.exists()).collect();
        if let Some(d) = self.data.take() {
            let files: Vec<FileEntry> = d.files.into_iter().filter(|f| !gone.contains(&f.path)).collect();
            let elapsed = d.elapsed;
            let mut nd = scan::summarize(d.roots, files, d.dir_count, d.errors);
            nd.elapsed = elapsed;
            self.data = Some(nd);
        }
        for g in &mut self.dupes {
            g.files.retain(|f| !gone.contains(&f.path));
        }
        self.dupes.retain(|g| g.files.len() > 1);
        self.cache_key.clear();
        self.message = Some(match res {
            Ok(()) => (format!("{n} item(ns) movido(s) para a Lixeira."), true),
            Err(e) => (format!("{} movido(s). Alguns falharam: {e}", gone.len()), false),
        });
    }
}

// ───────────────────────── widgets ─────────────────────────

fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(14)
        .inner_margin(16)
        .show(ui, add)
        .inner
}

fn primary(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_owned()).strong().color(Color32::WHITE))
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .corner_radius(10)
}

fn stat(ui: &mut Ui, label: &str, value: String, color: Color32) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(label).color(MUTED).size(12.5));
        ui.label(RichText::new(value).size(26.0).strong().color(color));
    });
}

fn bar(ui: &mut Ui, frac: f32, color: Color32, h: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    ui.painter().rect_filled(rect, h / 2.0, BORDER.gamma_multiply(0.6));
    let w = (rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { h } else { 0.0 });
    ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(w, h)), h / 2.0, color);
}

fn file_name(f: &FileEntry) -> String {
    f.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| f.path.display().to_string())
}

/// Linha de arquivo: checkbox · nome/caminho · data · tamanho · "Mostrar".
fn file_row(ui: &mut Ui, f: &FileEntry, frac: f32, selected: &mut HashSet<PathBuf>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
    let p = ui.painter();
    if ui.rect_contains_pointer(rect) {
        p.rect_filled(rect, 10, CARD);
    }
    p.rect_filled(
        Rect::from_min_size(rect.left_bottom() + vec2(12.0, -5.0), vec2(((rect.width() - 24.0) * frac).max(2.0), 2.5)),
        2,
        ACCENT.gamma_multiply(0.6),
    );
    let mut c = ui.new_child(
        egui::UiBuilder::new().max_rect(rect.shrink2(vec2(10.0, 4.0))).layout(Layout::left_to_right(Align::Center)),
    );
    let mut sel = selected.contains(&f.path);
    if c.checkbox(&mut sel, "").changed() {
        if sel {
            selected.insert(f.path.clone());
        } else {
            selected.remove(&f.path);
        }
    }
    let w = (c.available_width() - 290.0).max(120.0);
    c.allocate_ui(vec2(w, 40.0), |ui| {
        ui.set_width(w);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.add(egui::Label::new(RichText::new(file_name(f)).strong()).truncate());
            let dir = f.path.parent().map(|p| p.display().to_string()).unwrap_or_default();
            ui.add(egui::Label::new(RichText::new(dir).color(MUTED).size(12.0)).truncate());
        });
    });
    c.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if ui.button("Mostrar").on_hover_text("Abrir no Explorador").clicked() {
            let _ = opener::reveal(&f.path);
        }
        ui.add_sized([84.0, 20.0], egui::Label::new(RichText::new(human(f.size)).strong().color(ACCENT2)));
        ui.add_sized([84.0, 20.0], egui::Label::new(RichText::new(date(f.modified)).color(MUTED)));
    });
}

fn empty_state(ui: &mut Ui, text: &str) {
    ui.add_space(60.0);
    ui.vertical_centered(|ui| ui.label(RichText::new(text).color(MUTED).size(16.0)));
}

// ───────────────────────── UI principal ─────────────────────────

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll();
        if self.running {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_path_buf())) {
            let dir = if p.is_dir() { Some(p) } else { p.parent().map(|x| x.to_path_buf()) };
            if let Some(d) = dir {
                self.start(&ctx, vec![d]);
            }
        }
        self.refresh_cache();

        egui::Panel::left("nav").exact_size(220.0).frame(egui::Frame::new().fill(PANEL).inner_margin(14)).show(ui, |ui| self.sidebar(ui));
        egui::Panel::top("top").frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(24, 14))).show(ui, |ui| self.topbar(ui, &ctx));
        if !self.selected.is_empty() {
            egui::Panel::bottom("actions")
                .frame(egui::Frame::new().fill(PANEL).stroke(Stroke::new(1.0, BORDER)).inner_margin(egui::Margin::symmetric(24, 12)))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} selecionado(s)", self.selected.len())).strong());
                        ui.label(RichText::new(format!("· {}", human(self.selected_size()))).color(ACCENT2).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let del = egui::Button::new(RichText::new("Mover para a Lixeira").strong().color(Color32::WHITE))
                                .fill(DANGER)
                                .stroke(Stroke::NONE);
                            if ui.add(del).clicked() {
                                self.confirm = true;
                            }
                            if ui.button("Limpar seleção").clicked() {
                                self.selected.clear();
                            }
                        });
                    });
                });
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(BG).inner_margin(egui::Margin::symmetric(24, 8))).show(ui, |ui| {
            if self.data.is_some() {
                self.content(ui);
            } else if self.running {
                self.progress_screen(ui);
            } else {
                self.welcome(ui, &ctx);
            }
        });
        self.confirm_dialog(&ctx);
    }
}

impl App {
    fn sidebar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 10, ACCENT);
            p.circle_stroke(r.center() - vec2(2.0, 2.0), 8.0, Stroke::new(3.0, Color32::WHITE));
            p.line_segment([r.center() + vec2(4.0, 4.0), r.center() + vec2(10.0, 10.0)], Stroke::new(3.5, ACCENT2));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new(APP).strong().size(18.0));
                ui.label(RichText::new("Analisador de disco").color(MUTED).size(11.5));
            });
        });
        ui.add_space(22.0);
        let n_dup = if self.dupes_ready { Some(self.dupes.len()) } else { None };
        let items = [
            (View::Overview, "Visão geral", None),
            (View::Largest, "Maiores arquivos", None),
            (View::Folders, "Maiores pastas", None),
            (View::Dupes, "Duplicados", n_dup),
            (View::Old, "Arquivos antigos", None),
        ];
        for (v, label, badge) in items {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
            let active = self.view == v;
            let p = ui.painter();
            if active {
                p.rect_filled(rect, 10, ACCENT.gamma_multiply(0.22));
                p.rect_filled(Rect::from_min_size(rect.min + vec2(0.0, 9.0), vec2(3.5, 20.0)), 2, ACCENT);
            } else if resp.hovered() {
                p.rect_filled(rect, 10, CARD);
            }
            p.text(
                rect.left_center() + vec2(16.0, 0.0),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(14.5),
                if active { TEXT } else { MUTED },
            );
            if let Some(n) = badge {
                p.text(rect.right_center() - vec2(12.0, 0.0), egui::Align2::RIGHT_CENTER, n.to_string(), egui::FontId::proportional(12.5), ACCENT2);
            }
            if resp.clicked() && self.data.is_some() {
                self.view = v;
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.label(RichText::new("Arraste uma pasta para cá\npara analisar.").color(MUTED).size(11.5));
        });
    }

    fn topbar(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            let title = match (self.data.is_some(), self.view) {
                (false, _) => "Começar",
                (_, View::Overview) => "Visão geral",
                (_, View::Largest) => "Maiores arquivos",
                (_, View::Folders) => "Maiores pastas",
                (_, View::Dupes) => "Arquivos duplicados",
                (_, View::Old) => "Arquivos antigos",
            };
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new(title).heading().strong());
                if !self.roots.is_empty() {
                    let r = self.roots.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("  +  ");
                    ui.add(egui::Label::new(RichText::new(r).color(MUTED).size(12.5)).truncate());
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.running {
                    if ui.button("Cancelar").clicked() {
                        self.prog.cancel.store(true, Relaxed);
                    }
                } else if ui.add(primary("Analisar pasta…")).clicked() {
                    self.pick_folder(ctx);
                } else if let (r, true) = (self.roots.clone(), self.data.is_some()) {
                    if ui.button("Reanalisar").clicked() {
                        self.start(ctx, r);
                    }
                }
                if !self.running {
                    egui::ComboBox::from_id_salt("dupmin")
                        .selected_text(format!("Duplicados {}", DUP_MIN[self.dup_idx].0))
                        .show_ui(ui, |ui| {
                            for (i, (l, _)) in DUP_MIN.iter().enumerate() {
                                ui.selectable_value(&mut self.dup_idx, i, *l);
                            }
                        });
                }
            });
        });
        if let Some((m, ok)) = &self.message {
            ui.add_space(6.0);
            ui.label(RichText::new(m).color(if *ok { OK } else { DANGER }));
        }
        if self.running && self.data.is_some() {
            let (d, t) = (self.prog.hash_done.load(Relaxed), self.prog.hash_total.load(Relaxed));
            ui.add_space(6.0);
            ui.add(
                egui::ProgressBar::new(if t == 0 { 0.0 } else { d as f32 / t as f32 })
                    .animate(true)
                    .desired_height(14.0)
                    .fill(ACCENT)
                    .text(format!("Procurando duplicados… {} de {}", num(d), num(t))),
            );
        }
    }

    fn welcome(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.16);
            ui.label(RichText::new("Descubra o que está ocupando seu espaço").size(32.0).strong());
            ui.add_space(4.0);
            ui.label(RichText::new("Maiores arquivos e pastas, duplicados e arquivos esquecidos — em segundos.").color(MUTED).size(16.0));
            ui.add_space(26.0);
            if ui.add_sized([230.0, 46.0], primary("Escolher pasta…")).clicked() {
                self.pick_folder(ctx);
            }
            ui.add_space(10.0);
            if ui.add_sized([230.0, 40.0], egui::Button::new(RichText::new("Analisar todas as unidades").strong()).stroke(Stroke::new(1.0, ACCENT))).clicked() {
                let all = self.drives.clone();
                self.start(ctx, all);
            }
            ui.add_space(22.0);
            ui.label(RichText::new("ou analise um disco específico").color(MUTED));
            ui.add_space(8.0);
            let drives = self.drives.clone();
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - drives.len() as f32 * 96.0).max(0.0) / 2.0);
                for d in drives {
                    if ui.add_sized([86.0, 50.0], egui::Button::new(RichText::new(d.display().to_string()).strong().size(16.0))).clicked() {
                        self.start(ctx, vec![d]);
                    }
                }
            });
        });
    }

    fn progress_screen(&mut self, ui: &mut Ui) {
        ui.add_space(ui.available_height() * 0.25);
        ui.vertical_centered(|ui| {
            ui.add(egui::Spinner::new().size(42.0).color(ACCENT));
            ui.add_space(14.0);
            ui.label(RichText::new("Analisando…").size(26.0).strong());
            ui.add_space(6.0);
            ui.label(RichText::new(format!("{} arquivos · {}", num(self.prog.files.load(Relaxed)), human(self.prog.bytes.load(Relaxed)))).size(18.0).color(ACCENT2));
        });
    }

    fn content(&mut self, ui: &mut Ui) {
        match self.view {
            View::Overview => self.overview(ui),
            View::Largest | View::Old => self.file_list(ui),
            View::Folders => self.folders(ui),
            View::Dupes => self.dupes_view(ui),
        }
    }

    fn overview(&mut self, ui: &mut Ui) {
        let d = self.data.as_ref().unwrap();
        let wasted: u64 = self.dupes.iter().map(|g| g.wasted()).sum();
        let mut cats = [(0u64, 0u64); 8];
        for e in &d.exts {
            let c = &mut cats[category(&e.ext)];
            c.0 += e.size;
            c.1 += e.count;
        }
        let big: Vec<&FileEntry> = d.files.iter().take_while(|f| f.size >= 1 << 30).collect();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            ui.columns(4, |c| {
                stat(&mut c[0], "Espaço usado", human(d.total_size), ACCENT2);
                stat(&mut c[1], "Arquivos", num(d.files.len() as u64), TEXT);
                stat(&mut c[2], "Pastas", num(d.dir_count), TEXT);
                let dup = if self.dupes_ready { human(wasted) } else { "calculando…".into() };
                stat(&mut c[3], "Desperdício em duplicados", dup, if wasted > 0 { DANGER } else { OK });
            });
            ui.add_space(6.0);
            card(ui, |ui| {
                ui.label(RichText::new("Por tipo de arquivo").strong().size(16.0));
                ui.add_space(6.0);
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                let total = d.total_size.max(1) as f32;
                let mut x = rect.left();
                let mut order: Vec<usize> = (0..8).collect();
                order.sort_by_key(|&i| std::cmp::Reverse(cats[i].0));
                for &i in &order {
                    let w = rect.width() * cats[i].0 as f32 / total;
                    if w >= 1.0 {
                        ui.painter().rect_filled(Rect::from_min_size(egui::pos2(x, rect.top()), vec2(w - 1.5, 18.0)), 4, CATEGORIES[i].1);
                    }
                    x += w;
                }
                ui.add_space(10.0);
                for &i in &order {
                    if cats[i].1 == 0 {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        ui.painter().rect_filled(r, 4, CATEGORIES[i].1);
                        cell(ui, 110.0, RichText::new(CATEGORIES[i].0));
                        cell(ui, 80.0, RichText::new(human(cats[i].0)).strong());
                        ui.label(RichText::new(format!("{:.1}%  ·  {} arquivos", cats[i].0 as f32 * 100.0 / total, num(cats[i].1))).color(MUTED));
                    });
                }
            });
            ui.add_space(6.0);
            ui.columns(2, |c| {
                card(&mut c[0], |ui| {
                    ui.set_min_height(260.0);
                    ui.label(RichText::new("Extensões que mais pesam").strong().size(16.0));
                    ui.add_space(6.0);
                    let max = d.exts.first().map(|e| e.size).unwrap_or(1).max(1) as f32;
                    for e in d.exts.iter().take(9) {
                        ui.horizontal(|ui| {
                            let name = if e.ext.is_empty() { "(sem extensão)".to_string() } else { format!(".{}", e.ext) };
                            cell(ui, 100.0, RichText::new(name).strong());
                            cell(ui, 72.0, RichText::new(human(e.size)).color(ACCENT2));
                            bar(ui, e.size as f32 / max, CATEGORIES[category(&e.ext)].1, 8.0);
                        });
                    }
                });
                card(&mut c[1], |ui| {
                    ui.set_min_height(260.0);
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Sugestões").strong().size(16.0));
                    ui.add_space(8.0);
                    if self.dupes_ready && wasted > 0 {
                        ui.label(RichText::new(format!("• {} podem ser liberados removendo {} grupos de duplicados.", human(wasted), num(self.dupes.len() as u64))).color(TEXT));
                    } else if !self.dupes_ready {
                        ui.label(RichText::new("• Procurando duplicados em segundo plano…").color(MUTED));
                    }
                    if !big.is_empty() {
                        let s: u64 = big.iter().map(|f| f.size).sum();
                        ui.label(format!("• {} arquivo(s) acima de 1 GB ocupam {}.", big.len(), human(s)));
                    }
                    if let Some(f) = d.files.first() {
                        ui.label(format!("• O maior arquivo é {} ({}).", file_name(f), human(f.size)));
                    }
                    if let Some(f) = d.folders.first() {
                        ui.label(format!("• A pasta mais pesada é {} ({}).", f.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), human(f.size)));
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("Análise em {:.1}s · {} itens sem permissão de leitura", d.elapsed.as_secs_f32(), num(d.errors))).color(MUTED).size(12.0));
                });
            });
        });
    }

    fn file_list(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.search).hint_text("Buscar por nome ou pasta…").desired_width(300.0));
            egui::ComboBox::from_id_salt("minsize").selected_text(SIZES[self.size_idx].0).show_ui(ui, |ui| {
                for (i, (l, _)) in SIZES.iter().enumerate() {
                    ui.selectable_value(&mut self.size_idx, i, *l);
                }
            });
            if self.view == View::Old {
                ui.label("Sem alterações há mais de");
                ui.add(egui::Slider::new(&mut self.years, 1..=10).suffix(" ano(s)"));
            }
            ui.label(RichText::new(format!("{} resultado(s)", num(self.cache.len() as u64))).color(MUTED));
        });
        ui.add_space(4.0);
        let d = self.data.as_ref().unwrap();
        if self.cache.is_empty() {
            return empty_state(ui, "Nenhum arquivo encontrado com esses filtros.");
        }
        let max = d.files[self.cache[0]].size.max(1) as f32;
        let (cache, sel) = (&self.cache, &mut self.selected);
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show_rows(ui, 52.0, cache.len(), |ui, rows| {
            for r in rows {
                let f = &d.files[cache[r]];
                file_row(ui, f, f.size as f32 / max, sel);
            }
        });
    }

    fn folders(&mut self, ui: &mut Ui) {
        let d = self.data.as_ref().unwrap();
        let max = d.folders.first().map(|f| f.size).unwrap_or(1).max(1) as f32;
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show_rows(ui, 52.0, d.folders.len(), |ui, rows| {
            for r in rows {
                let f = &d.folders[r];
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
                if ui.rect_contains_pointer(rect) {
                    ui.painter().rect_filled(rect, 10, CARD);
                }
                ui.painter().rect_filled(
                    Rect::from_min_size(rect.left_bottom() + vec2(12.0, -5.0), vec2(((rect.width() - 24.0) * f.size as f32 / max).max(2.0), 2.5)),
                    2,
                    ACCENT2.gamma_multiply(0.6),
                );
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(14.0, 4.0))).layout(Layout::left_to_right(Align::Center)));
                let w = (c.available_width() - 270.0).max(120.0);
                c.allocate_ui(vec2(w, 40.0), |ui| {
                    ui.set_width(w);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.add(egui::Label::new(RichText::new(f.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).strong()).truncate());
                        ui.add(egui::Label::new(RichText::new(f.path.display().to_string()).color(MUTED).size(12.0)).truncate());
                    });
                });
                c.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Mostrar").clicked() {
                        let _ = opener::open(&f.path);
                    }
                    ui.add_sized([84.0, 20.0], egui::Label::new(RichText::new(human(f.size)).strong().color(ACCENT2)));
                    ui.add_sized([110.0, 20.0], egui::Label::new(RichText::new(format!("{} arquivos", num(f.files))).color(MUTED)));
                });
            }
        });
    }

    fn dupes_view(&mut self, ui: &mut Ui) {
        if !self.dupes_ready {
            let (d, t) = (self.prog.hash_done.load(Relaxed), self.prog.hash_total.load(Relaxed));
            ui.add_space(80.0);
            ui.vertical_centered(|ui| {
                ui.add(egui::Spinner::new().size(36.0).color(ACCENT));
                ui.add_space(10.0);
                ui.label(RichText::new(format!("Comparando conteúdo dos arquivos… {} de {}", num(d), num(t))).size(16.0));
            });
            return;
        }
        if self.dupes.is_empty() {
            return empty_state(ui, "Nenhum arquivo duplicado encontrado. Tudo limpo!");
        }
        let wasted: u64 = self.dupes.iter().map(|g| g.wasted()).sum();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} grupos · {} desperdiçados", num(self.dupes.len() as u64), human(wasted))).strong().color(DANGER));
            if ui.add(primary("Selecionar todos os extras")).on_hover_text("Mantém a cópia mais antiga de cada grupo").clicked() {
                for g in &self.dupes {
                    self.selected.extend(g.files.iter().skip(1).map(|f| f.path.clone()));
                }
            }
        });
        ui.add_space(4.0);
        let sel = &mut self.selected;
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            for g in self.dupes.iter().take(MAX_GROUPS) {
                card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(RichText::new(file_name(&g.files[0])).strong().size(15.5));
                            ui.label(RichText::new(format!("{} cópias · {} cada · {} desperdiçados", g.files.len(), human(g.size), human(g.wasted()))).color(MUTED).size(12.5));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Selecionar extras").on_hover_text("Mantém a mais antiga").clicked() {
                                sel.extend(g.files.iter().skip(1).map(|f| f.path.clone()));
                            }
                        });
                    });
                    for (i, f) in g.files.iter().enumerate() {
                        file_row(ui, f, if i == 0 { 1.0 } else { 0.0 }, sel);
                    }
                });
                ui.add_space(4.0);
            }
            if self.dupes.len() > MAX_GROUPS {
                ui.label(RichText::new(format!("Mostrando os {MAX_GROUPS} maiores grupos de {}.", num(self.dupes.len() as u64))).color(MUTED));
            }
        });
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm {
            return;
        }
        let whole_group = self.dupes.iter().any(|g| g.files.iter().all(|f| self.selected.contains(&f.path)));
        let (n, size) = (self.selected.len(), self.selected_size());
        egui::Window::new("Confirmar")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(380.0);
                ui.label(RichText::new(format!("Mover {n} item(ns) para a Lixeira?")).strong().size(17.0));
                ui.label(RichText::new(format!("Libera {}. Você poderá restaurar pela Lixeira do Windows.", human(size))).color(MUTED));
                if whole_group {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Atenção: você selecionou todas as cópias de um arquivo duplicado.").color(DANGER));
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Mover para a Lixeira").strong().color(Color32::WHITE)).fill(DANGER)).clicked() {
                        self.confirm = false;
                        self.delete_selected();
                    }
                    if ui.button("Cancelar").clicked() {
                        self.confirm = false;
                    }
                });
            });
    }
}

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP)
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([900.0, 560.0])
        .with_drag_and_drop(true);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    eframe::run_native(
        APP,
        eframe::NativeOptions { viewport, ..Default::default() },
        Box::new(|cc| {
            let mut app = App::new(cc);
            if let Some(p) = std::env::args_os().nth(1).map(PathBuf::from).filter(|p| p.is_dir()) {
                app.start(&cc.egui_ctx, vec![p]);
            }
            Ok(Box::new(app))
        }),
    )
}

/// Célula de largura fixa com texto alinhado à esquerda.
fn cell(ui: &mut Ui, w: f32, text: RichText) {
    ui.allocate_ui_with_layout(vec2(w, 18.0), Layout::left_to_right(Align::Center), |ui| {
        ui.add(egui::Label::new(text).truncate());
    });
}
