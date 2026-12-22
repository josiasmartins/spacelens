//! Duplicate groups screen.

use super::*;

impl App {
    pub(super) fn dupes_view(&mut self, ui: &mut Ui) {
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
                self.select_all_extras();
            }
        });
        ui.add_space(4.0);
        let (sel, root) = (&mut self.selected, self.system_root.as_deref());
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
                                sel.extend(g.files.iter().skip(1).map(|f| (f.path.clone(), f.size)));
                            }
                        });
                    });
                    for (i, f) in g.files.iter().enumerate() {
                        file_row(ui, f, if i == 0 { 1.0 } else { 0.0 }, sel, protect::assess(&f.path, root));
                    }
                });
                ui.add_space(4.0);
            }
            if self.dupes.len() > MAX_GROUPS {
                ui.label(RichText::new(format!("Mostrando os {MAX_GROUPS} maiores grupos de {}.", num(self.dupes.len() as u64))).color(MUTED));
            }
        });
    }
}
