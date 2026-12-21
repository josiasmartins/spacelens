//! Confirmation dialog before moving files to the Recycle Bin.

use super::*;

impl App {
    pub(super) fn confirm_dialog(&mut self, ctx: &egui::Context) {
        if !self.confirm {
            return;
        }
        let whole_group = self.dupes.iter().any(|g| g.files.iter().all(|f| self.selected.contains_key(&f.path)));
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

impl App {
    /// Bar at the bottom while something is selected.
    pub(super) fn action_bar(&mut self, ui: &mut Ui) {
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
    }
}
