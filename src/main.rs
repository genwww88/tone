// Tone («Тон») — минималистичный файловый менеджер для Linux на Rust (egui/eframe).
// Одно нативное окно, прямой доступ к файловой системе, без WebView и сети.

mod app;
mod fs_ops;
mod icons;
mod mime;
mod model;
mod scan;
mod theme;
mod wallpaper;

use eframe::egui;
use std::sync::Arc;

fn window_icon() -> Option<Arc<egui::IconData>> {
    let bytes = include_bytes!("../assets/icon-256.png");
    let img = image::load_from_memory(bytes).ok()?.to_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(egui::IconData { rgba: img.into_raw(), width, height }))
}

fn main() -> Result<(), eframe::Error> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Tone")
        .with_app_id("ton")
        .with_inner_size([1360.0, 860.0])
        .with_min_inner_size([1120.0, 700.0]);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        // На Wayland (особенно Hyprland) vsync внутри eglSwapBuffers может
        // заблокироваться, если окно перекрыто. Темп задаём сами через
        // request_repaint_after, поэтому свап делаем без ожидания.
        vsync: false,
        ..Default::default()
    };
    eframe::run_native("Tone", options, Box::new(|cc| Ok(Box::new(app::TonApp::new(cc)))))
}
