#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod theme;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Sync Everything")
            .with_inner_size([1060.0, 760.0])
            .with_min_inner_size([860.0, 620.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Sync Everything",
        options,
        Box::new(|cc| Ok(Box::new(app::SyncApp::new(cc)))),
    )
}
