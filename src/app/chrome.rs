//! Sidebar navigation and the top bar.

use super::*;

impl App {
    pub(super) fn sidebar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 10, ACCENT);
            p.circle_stroke(r.center() - vec2(2.0, 2.0), 8.0, Stroke::new(3.0, Color32::WHITE));
            p.line_segment([r.center() + vec2(4.0, 4.0), r.center() + vec2(10.0, 10.0)], Stroke::new(3.5, ACCENT2));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.label(RichText::new(APP_NAME).strong().size(18.0));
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
            (View::Cleanup, "Limpeza", None),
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
            if resp.clicked() && (self.data.is_some() || v == View::Cleanup || self.view == View::Cleanup) {
                self.view = v;
            }
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.label(RichText::new("Arraste uma pasta para cá\npara analisar.").color(MUTED).size(11.5));
        });
    }

    pub(super) fn topbar(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            let title = match (self.data.is_some(), self.view) {
                (_, View::Cleanup) => "Limpeza do disco",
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
                    .desired_height(22.0)
                    .fill(ACCENT)
                    .text(format!("Procurando duplicados… {} de {}", num(d), num(t))),
            );
        }
    }
}
