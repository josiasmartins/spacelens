//! Tema escuro, fontes e funções de formatação.

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, Stroke, TextStyle};
use std::time::SystemTime;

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

pub fn human(bytes: u64) -> String {
    const U: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else if v >= 100.0 {
        format!("{v:.0} {}", U[i])
    } else if v >= 10.0 {
        format!("{v:.1} {}", U[i])
    } else {
        format!("{v:.2} {}", U[i])
    }
}

pub fn num(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// dd/mm/aaaa a partir de um SystemTime (UTC).
pub fn date(t: Option<SystemTime>) -> String {
    let Some(t) = t else { return "—".into() };
    let Ok(d) = t.duration_since(SystemTime::UNIX_EPOCH) else { return "—".into() };
    let z = (d.as_secs() / 86400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    format!("{day:02}/{month:02}/{year}")
}

pub const CATEGORIES: [(&str, Color32); 8] = [
    ("Vídeos", Color32::from_rgb(0xF4, 0x5B, 0x69)),
    ("Imagens", Color32::from_rgb(0x22, 0xD3, 0xEE)),
    ("Áudio", Color32::from_rgb(0xFF, 0xB0, 0x3B)),
    ("Documentos", Color32::from_rgb(0x7C, 0x6C, 0xFF)),
    ("Compactados", Color32::from_rgb(0xE0, 0x6C, 0xF0)),
    ("Programas", Color32::from_rgb(0x3D, 0xDC, 0x97)),
    ("Código", Color32::from_rgb(0x5B, 0x9B, 0xFF)),
    ("Outros", Color32::from_rgb(0x6B, 0x72, 0x88)),
];

pub fn category(ext: &str) -> usize {
    match ext {
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "mpg" | "mpeg" | "ts" | "vob" => 0,
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "heic" | "raw" | "cr2" | "nef" | "psd" | "svg" | "ico" => 1,
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => 2,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "odt" | "ods" | "rtf" | "csv" | "epub" | "md" => 3,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" | "img" | "cab" | "vhd" | "vhdx" | "vmdk" => 4,
        "exe" | "dll" | "msi" | "sys" | "bin" | "dat" | "pak" | "lib" | "pdb" | "obj" | "rlib" | "so" => 5,
        "rs" | "py" | "js" | "jsx" | "tsx" | "html" | "css" | "json" | "c" | "cpp" | "h" | "java" | "cs" | "go" | "toml" | "yml" | "yaml" | "xml" | "php" | "kt" | "swift" | "dart" | "o" | "class" | "map" => 6,
        _ => 7,
    }
}
