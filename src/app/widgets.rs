//! Reusable egui widgets: cards, stat tiles, bars, file rows.

use super::*;

pub(super) fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(14)
        .inner_margin(16)
        .show(ui, add)
        .inner
}

pub(super) fn primary(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_owned()).strong().color(Color32::WHITE))
        .fill(ACCENT)
        .stroke(Stroke::NONE)
        .corner_radius(10)
}

pub(super) fn stat(ui: &mut Ui, label: &str, value: String, color: Color32) {
    card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(label).color(MUTED).size(12.5));
        ui.label(RichText::new(value).size(26.0).strong().color(color));
    });
}

pub(super) fn bar(ui: &mut Ui, frac: f32, color: Color32, h: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
    ui.painter().rect_filled(rect, h / 2.0, BORDER.gamma_multiply(0.6));
    let w = (rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { h } else { 0.0 });
    ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(w, h)), h / 2.0, color);
}

pub(super) fn file_name(f: &FileEntry) -> String {
    f.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| f.path.display().to_string())
}

/// Linha de arquivo: checkbox · nome/caminho · data · tamanho · "Mostrar".
pub(super) fn file_row(
    ui: &mut Ui,
    f: &FileEntry,
    frac: f32,
    selected: &mut HashMap<PathBuf, u64>,
    risk: Option<Risk>,
) {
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
    let mut sel = selected.contains_key(&f.path);
    if c.checkbox(&mut sel, "").changed() {
        if sel {
            selected.insert(f.path.clone(), f.size);
        } else {
            selected.remove(&f.path);
        }
    }
    let w = (c.available_width() - 380.0).max(120.0);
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
        if let Some(risk) = risk {
            let tag = if risk.level == Level::Critical { "SISTEMA" } else { "IMPORTANTE" };
            ui.label(RichText::new(tag).strong().size(11.5).color(DANGER)).on_hover_text(risk.reason);
        }
    });
}

pub(super) fn empty_state(ui: &mut Ui, text: &str) {
    ui.add_space(60.0);
    ui.vertical_centered(|ui| ui.label(RichText::new(text).color(MUTED).size(16.0)));
}

/// Fixed-width cell with left-aligned text.
pub(super) fn cell(ui: &mut Ui, w: f32, text: RichText) {
    ui.allocate_ui_with_layout(vec2(w, 18.0), Layout::left_to_right(Align::Center), |ui| {
        ui.add(egui::Label::new(text).truncate());
    });
}
