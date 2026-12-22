//! Largest files / old files list and the folders list.

use super::*;

impl App {
    pub(super) fn file_list(&mut self, ui: &mut Ui) {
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
        let (cache, sel, root) = (&self.cache, &mut self.selected, self.system_root.as_deref());
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show_rows(ui, 52.0, cache.len(), |ui, rows| {
            for r in rows {
                let f = &d.files[cache[r]];
                file_row(ui, f, f.size as f32 / max, sel, protect::assess(&f.path, root));
            }
        });
    }

    pub(super) fn folders(&mut self, ui: &mut Ui) {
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
}
