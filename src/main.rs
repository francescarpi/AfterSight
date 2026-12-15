mod app;
mod diff;
mod fonts;
mod git;
mod highlight;
mod icons;
mod review;
mod settings;
mod theme;
mod ui;
mod widgets;
mod worker;

use std::path::PathBuf;

use eframe::egui;

fn main() -> eframe::Result {
    let initial_path = std::env::args_os().nth(1).map(PathBuf::from);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("AfterSight")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([760.0, 420.0])
        .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("valid icon png"));
    if ui::CUSTOM_TITLEBAR {
        viewport = viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false);
    }

    eframe::run_native(
        "aftersight",
        eframe::NativeOptions { viewport, ..Default::default() },
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, initial_path)))),
    )
}
