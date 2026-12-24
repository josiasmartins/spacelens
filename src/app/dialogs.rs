//! The action bar and the confirmation dialogs.

use super::*;

/// How many risky files the confirmation lists by name.
const LISTED_RISKS: usize = 6;

pub(super) fn window(title: &str) -> egui::Window<'_> {
    egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
}

pub(super) fn danger_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_owned()).strong().color(Color32::WHITE)).fill(DANGER)
}

impl App {
    pub(super) fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let (n, size) = (self.selected.len(), self.selected_size());
        let Some(pending) = &mut self.pending else { return };
        let (mut confirm, mut cancel) = (false, false);
        window("Confirmar").show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new(format!("Mover {n} item(ns) para a Lixeira?")).strong().size(17.0));
            ui.label(
                RichText::new(format!("Libera {}. Você poderá restaurar pela Lixeira do Windows.", human(size))).color(MUTED),
            );
            if pending.whole_group {
                ui.add_space(6.0);
                ui.label(RichText::new("Atenção: você selecionou todas as cópias de um arquivo duplicado.").color(DANGER));
            }
            if !pending.risks.is_empty() {
                ui.add_space(8.0);
                let title = if pending.risks[0].1.level == Level::Critical {
                    "PERIGO: há arquivos que o Windows usa. Apagar pode impedir o computador de funcionar."
                } else {
                    "Atenção: há arquivos importantes que programas usam."
                };
                ui.label(RichText::new(title).strong().color(DANGER));
                for (path, risk) in pending.risks.iter().take(LISTED_RISKS) {
                    ui.add(egui::Label::new(RichText::new(format!("• {} — {}", path.display(), risk.reason)).size(12.5)).wrap());
                }
                if pending.risks.len() > LISTED_RISKS {
                    ui.label(format!("… e mais {}.", pending.risks.len() - LISTED_RISKS));
                }
                ui.checkbox(&mut pending.acknowledged, "Entendo o risco e quero apagar mesmo assim");
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                confirm = ui.add_enabled(pending.allowed(), danger_button("Mover para a Lixeira")).clicked();
                cancel = ui.button("Cancelar").clicked();
            });
        });
        if confirm {
            self.confirm_removal();
        }
        if cancel {
            self.pending = None;
        }
    }

    /// Shown when Windows refused files because they do not fit in the Recycle Bin.
    pub(super) fn too_large_dialog(&mut self, ctx: &egui::Context) {
        if self.too_large.is_empty() {
            return;
        }
        let size: u64 = self.too_large.iter().map(|(_, s)| s).sum();
        let (mut delete, mut keep) = (false, false);
        window("Grande demais para a Lixeira").show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(
                RichText::new(format!("{} arquivo(s), {}, não cabem na Lixeira.", self.too_large.len(), human(size)))
                    .strong()
                    .size(17.0),
            );
            for (path, _) in self.too_large.iter().take(LISTED_RISKS) {
                let note = self.risk_of(path).map(|r| format!(" — {}", r.reason)).unwrap_or_default();
                ui.add(egui::Label::new(RichText::new(format!("• {}{note}", path.display())).size(12.5)).wrap());
            }
            ui.add_space(6.0);
            ui.label(RichText::new("Apagar permanentemente? Não será possível recuperar.").color(DANGER));
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                delete = ui.add(danger_button("Apagar permanentemente")).clicked();
                keep = ui.button("Manter os arquivos").clicked();
            });
        });
        if delete {
            self.delete_too_large();
        }
        if keep {
            self.too_large.clear();
        }
    }

    /// Bar at the bottom while something is selected.
    pub(super) fn action_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} selecionado(s)", self.selected.len())).strong());
            ui.label(RichText::new(format!("· {}", human(self.selected_size()))).color(ACCENT2).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.add(danger_button("Mover para a Lixeira").stroke(Stroke::NONE)).clicked() {
                    self.open_confirm();
                }
                if ui.button("Limpar seleção").clicked() {
                    self.selected.clear();
                }
            });
        });
    }
}
