//! The "Limpeza" screen: find junk, let the user choose, confirm, clean.

use super::*;
use spacelens::cleanup::{self, Group, Kind, Places};

/// Files listed when a card is expanded.
const LISTED: usize = 50;

enum Job {
    Found(Vec<Group>),
    Done(discard::Outcome, HashMap<PathBuf, u64>),
}

#[derive(Default)]
pub struct Cleanup {
    places: Places,
    rx: Option<mpsc::Receiver<Job>>,
    /// `None` until the first analysis finishes.
    pub groups: Option<Vec<Group>>,
    pub chosen: HashSet<Kind>,
    pub confirm: bool,
}

impl Cleanup {
    pub fn new() -> Self {
        Cleanup { places: Places::from_env(), ..Default::default() }
    }

    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }

    fn picked(&self) -> impl Iterator<Item = &Group> {
        self.groups.iter().flatten().filter(|g| self.chosen.contains(&g.kind))
    }

    pub fn chosen_bytes(&self) -> u64 {
        self.picked().map(Group::size).sum()
    }

    fn chosen_files(&self) -> usize {
        self.picked().map(|g| g.files.len()).sum()
    }

    pub fn toggle(&mut self, kind: Kind) {
        if !self.chosen.remove(&kind) && self.groups.iter().flatten().any(|g| g.kind == kind) {
            self.chosen.insert(kind);
        }
    }
}

impl App {
    pub(super) fn analyze_junk(&mut self, ctx: &egui::Context) {
        if self.cleanup.busy() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.cleanup.rx = Some(rx);
        self.cleanup.groups = None;
        self.cleanup.confirm = false;
        let (places, ctx) = (self.cleanup.places.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(Job::Found(cleanup::find(&places)));
            ctx.request_repaint();
        });
    }

    pub(super) fn run_cleanup(&mut self, ctx: &egui::Context) {
        if !self.cleanup.confirm || self.cleanup.busy() {
            return;
        }
        self.cleanup.confirm = false;
        let groups: Vec<Group> = self.cleanup.picked().cloned().collect();
        let (tx, rx) = mpsc::channel();
        self.cleanup.rx = Some(rx);
        let (mode, ctx) = (self.discard_mode.clone(), ctx.clone());
        std::thread::spawn(move || {
            let sizes = groups.iter().flat_map(|g| g.files.iter().map(|f| (f.path.clone(), f.size))).collect();
            let _ = tx.send(Job::Done(cleanup::clean(&groups, &mode), sizes));
            ctx.request_repaint();
        });
    }

    pub(super) fn poll_cleanup(&mut self, ctx: &egui::Context) {
        // the first visit starts the analysis by itself
        if self.view == View::Cleanup && self.cleanup.groups.is_none() {
            self.analyze_junk(ctx);
        }
        let Some(job) = self.cleanup.rx.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return;
        };
        self.cleanup.rx = None;
        match job {
            Job::Found(groups) => {
                self.cleanup.chosen = groups.iter().map(|g| g.kind).filter(|k| k.is_safe()).collect();
                self.cleanup.groups = Some(groups);
            }
            Job::Done(outcome, sizes) => {
                let freed: u64 = outcome.removed.iter().filter_map(|p| sizes.get(p)).sum();
                let kept = outcome.failed.len();
                self.too_large = outcome
                    .failed
                    .iter()
                    .filter(|(_, why)| *why == Failure::TooLarge)
                    .filter_map(|(p, _)| sizes.get(p).map(|&s| (p.clone(), s)))
                    .collect();
                let mut text = format!("Limpeza concluída: {} liberados ({} arquivos).", human(freed), num(outcome.removed.len() as u64));
                if kept > 0 {
                    text += &format!(" {} em uso ou sem permissão foram mantidos.", num(kept as u64));
                }
                self.forget(outcome.removed);
                self.message = Some((text, true));
                self.analyze_junk(ctx);
            }
        }
    }

    pub(super) fn cleanup_view(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let Some(groups) = &self.cleanup.groups else {
            ui.add_space(80.0);
            ui.vertical_centered(|ui| {
                ui.add(egui::Spinner::new().size(36.0).color(ACCENT));
                ui.add_space(10.0);
                ui.label(RichText::new("Procurando o que pode ser apagado com segurança…").size(16.0));
            });
            return;
        };
        let (bytes, files) = (self.cleanup.chosen_bytes(), self.cleanup.chosen_files());
        let (mut clean, mut again, mut toggled) = (false, false, None);
        let busy = self.cleanup.busy();
        card(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(human(bytes)).size(32.0).strong().color(OK));
                    ui.label(RichText::new("selecionados para liberar. Seus documentos, fotos e programas não entram aqui.").color(MUTED));
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if busy {
                        ui.add(egui::Spinner::new().color(ACCENT));
                        ui.label("Limpando…");
                    } else {
                        clean = ui.add_enabled(files > 0, primary("Limpar agora")).clicked();
                        again = ui.button("Analisar de novo").clicked();
                    }
                });
            });
        });
        ui.add_space(6.0);
        if groups.is_empty() {
            empty_state(ui, "Nada para limpar. Seu disco já está em ordem!");
        }
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            for (safe, title) in [(true, "Seguro para apagar"), (false, "Revise antes de marcar")] {
                if !groups.iter().any(|g| g.kind.is_safe() == safe) {
                    continue;
                }
                ui.label(RichText::new(title).strong().size(16.0));
                for g in groups.iter().filter(|g| g.kind.is_safe() == safe) {
                    card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let mut on = self.cleanup.chosen.contains(&g.kind);
                            if ui.add_enabled(!busy, egui::Checkbox::without_text(&mut on)).changed() {
                                toggled = Some(g.kind);
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                ui.label(RichText::new(g.kind.title()).strong().size(15.0));
                                ui.label(RichText::new(g.kind.about()).color(MUTED).size(12.5));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(human(g.size())).strong().color(ACCENT2));
                                ui.label(RichText::new(format!("{} arquivos", num(g.files.len() as u64))).color(MUTED));
                            });
                        });
                        egui::CollapsingHeader::new("Ver arquivos").id_salt(g.kind).show(ui, |ui| {
                            for f in g.files.iter().take(LISTED) {
                                let line = format!("{}  ·  {}", human(f.size), f.path.display());
                                ui.add(egui::Label::new(RichText::new(line).size(12.0).color(MUTED)).truncate());
                            }
                            if g.files.len() > LISTED {
                                ui.label(format!("… e mais {}.", num((g.files.len() - LISTED) as u64)));
                            }
                        });
                    });
                }
                ui.add_space(6.0);
            }
        });
        if let Some(kind) = toggled {
            self.cleanup.toggle(kind);
        }
        if clean {
            self.cleanup.confirm = true;
        }
        if again {
            self.message = None;
            self.analyze_junk(&ctx);
        }
    }

    pub(super) fn cleanup_dialog(&mut self, ctx: &egui::Context) {
        if !self.cleanup.confirm {
            return;
        }
        let (files, bytes) = (self.cleanup.chosen_files(), self.cleanup.chosen_bytes());
        let permanent = self.cleanup.picked().any(|g| g.kind.is_permanent());
        let restorable = self.cleanup.picked().any(|g| !g.kind.is_permanent());
        let (mut yes, mut no) = (false, false);
        dialogs::window("Limpar o disco").show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(RichText::new(format!("Apagar {} arquivos ({})?", num(files as u64), human(bytes))).strong().size(17.0));
            if permanent {
                ui.label(RichText::new("Caches e temporários são apagados de vez, para liberar o espaço agora.").color(DANGER));
            }
            if restorable {
                ui.label(RichText::new("Os instaladores vão para a Lixeira e podem ser restaurados.").color(MUTED));
            }
            ui.label(RichText::new("Feche os navegadores para limpar o cache por completo.").color(MUTED));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                yes = ui.add(dialogs::danger_button("Apagar")).clicked();
                no = ui.button("Cancelar").clicked();
            });
        });
        if yes {
            self.run_cleanup(ctx);
        }
        if no {
            self.cleanup.confirm = false;
        }
    }
}
