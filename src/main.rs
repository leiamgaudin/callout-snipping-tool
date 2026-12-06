mod app;
mod canvas;
mod export;
mod model;
mod project;
mod snip;

use app::CalloutApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Callout Snipping Tool",
        options,
        Box::new(|_cc| Ok(Box::new(CalloutApp::default()))),
    )
}
