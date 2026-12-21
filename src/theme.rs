//! Dark theme: colors, fonts and widget styling.

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, Stroke, TextStyle};

pub const BG: Color32 = Color32::from_rgb(0x0E, 0x10, 0x16);
pub const PANEL: Color32 = Color32::from_rgb(0x14, 0x17, 0x20);
pub const CARD: Color32 = Color32::from_rgb(0x1A, 0x1E, 0x2A);
pub const BORDER: Color32 = Color32::from_rgb(0x2A, 0x2F, 0x40);
pub const TEXT: Color32 = Color32::from_rgb(0xE8, 0xEA, 0xF2);
pub const MUTED: Color32 = Color32::from_rgb(0x8B, 0x92, 0xA8);
pub const ACCENT: Color32 = Color32::from_rgb(0x7C, 0x6C, 0xFF);
pub const ACCENT2: Color32 = Color32::from_rgb(0x22, 0xD3, 0xEE);
pub const DANGER: Color32 = Color32::from_rgb(0xF4, 0x5B, 0x69);
pub const OK: Color32 = Color32::from_rgb(0x3D, 0xDC, 0x97);

pub fn apply(ctx: &egui::Context) {
    // Segoe UI do Windows, se existir (visual nativo e acentos perfeitos).
    let mut fonts = FontDefinitions::default();
    for (name, file) in [("segoe", "segoeui.ttf"), ("segoe-bold", "segoeuib.ttf")] {
        let path = format!("C:\\Windows\\Fonts\\{file}");
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert(name.into(), std::sync::Arc::new(FontData::from_owned(bytes)));
            if name == "segoe" {
                fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, name.into());
            }
        }
    }
    ctx.set_fonts(fonts);

    ctx.global_style_mut(|s| {
        s.text_styles.insert(TextStyle::Heading, egui::FontId::proportional(24.0));
        s.text_styles.insert(TextStyle::Body, egui::FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Button, egui::FontId::proportional(14.5));
        s.text_styles.insert(TextStyle::Small, egui::FontId::proportional(12.0));
        s.spacing.item_spacing = egui::vec2(10.0, 8.0);
        s.spacing.button_padding = egui::vec2(14.0, 7.0);
        s.spacing.interact_size.y = 30.0;

        let v = &mut s.visuals;
        v.dark_mode = true;
        v.panel_fill = BG;
        v.window_fill = PANEL;
        v.extreme_bg_color = Color32::from_rgb(0x0A, 0x0C, 0x11);
        v.faint_bg_color = CARD;
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT.gamma_multiply(0.5);
        v.selection.stroke = Stroke::new(1.0, ACCENT);
        v.hyperlink_color = ACCENT2;
        v.window_stroke = Stroke::new(1.0, BORDER);
        v.window_corner_radius = 14.0.into();
        let r = 9.0;
        for (w, fill) in [
            (&mut v.widgets.inactive, CARD),
            (&mut v.widgets.hovered, Color32::from_rgb(0x25, 0x2A, 0x3B)),
            (&mut v.widgets.active, Color32::from_rgb(0x2E, 0x34, 0x4A)),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = Stroke::new(1.0, BORDER);
            w.corner_radius = r.into();
            w.fg_stroke = Stroke::new(1.0, TEXT);
        }
        v.widgets.noninteractive.corner_radius = r.into();
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    });
}

/// Color of each file category, same order as [`spacelens::format::CATEGORY_NAMES`].
pub const CATEGORY_COLORS: [Color32; 8] = [
    Color32::from_rgb(0xF4, 0x5B, 0x69), // videos
    Color32::from_rgb(0x22, 0xD3, 0xEE), // images
    Color32::from_rgb(0xFF, 0xB0, 0x3B), // audio
    Color32::from_rgb(0x7C, 0x6C, 0xFF), // documents
    Color32::from_rgb(0xE0, 0x6C, 0xF0), // archives
    Color32::from_rgb(0x3D, 0xDC, 0x97), // programs
    Color32::from_rgb(0x5B, 0x9B, 0xFF), // code
    Color32::from_rgb(0x6B, 0x72, 0x88), // other
];
