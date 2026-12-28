// Tone («Тон») — минималистичный файловый менеджер для Linux на Rust (egui/eframe).
// Одно нативное окно, прямой доступ к файловой системе, без WebView и сети.

mod app;
mod chooser;
mod fs_ops;
mod icons;
mod mime;
mod model;
mod portal;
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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // D-Bus-бэкенд xdg-desktop-portal (запускается через D-Bus-активацию).
    if args.iter().any(|a| a == "--portal-service") {
        if let Err(e) = portal::run_service() {
            eprintln!("Tone portal service: {}", e);
            std::process::exit(1);
        }
        return;
    }
    let pick_only = args.iter().any(|a| a == "--pick-file" || a == "--portal-pick" || a == "--pick-request");

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(if pick_only { "Open File" } else { "Tone" })
        .with_app_id("ton")
        .with_inner_size(if pick_only { [1180.0, 800.0] } else { [1360.0, 860.0] })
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
    if let Err(e) = eframe::run_native(
        if pick_only { "Open File" } else { "Tone" },
        options,
        Box::new(|cc| Ok(Box::new(app::TonApp::new(cc)))),
    ) {
        eprintln!("Tone: {}", e);
        std::process::exit(1);
    }
}
