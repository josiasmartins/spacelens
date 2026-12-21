//! SpaceLens — disk analyzer for Windows.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod theme;

use eframe::egui;
use std::path::PathBuf;

fn main() -> eframe::Result {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(app::APP_NAME)
        .with_inner_size([1180.0, 760.0])
        .with_min_inner_size([900.0, 560.0])
        .with_drag_and_drop(true);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")) {
        viewport = viewport.with_icon(icon);
    }
    // Folders to analyze right away: command line arguments or `SPACELENS_SCAN` (`;` separated).
    let roots = start_roots();
    eframe::run_native(
        app::APP_NAME,
        eframe::NativeOptions { viewport, ..Default::default() },
        Box::new(move |cc| {
            let mut app = app::App::new(cc);
            if !roots.is_empty() {
                app.start(&cc.egui_ctx, roots);
            }
            Ok(Box::new(app))
        }),
    )
}

fn start_roots() -> Vec<PathBuf> {
    let from_env = std::env::var("SPACELENS_SCAN")
        .map(|v| v.split(';').filter(|s| !s.is_empty()).map(PathBuf::from).collect::<Vec<_>>())
        .unwrap_or_default();
    let from_args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    from_env.into_iter().chain(from_args).filter(|p| p.is_dir()).collect()
}
