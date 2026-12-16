mod app;
#[cfg(test)]
mod app_tests;
mod diff;
mod fonts;
mod git;
mod highlight;
mod icons;
#[cfg(target_os = "macos")]
mod macos;
mod review;
mod settings;
mod shell;
#[cfg(test)]
mod testutil;
mod theme;
mod ui;
mod widgets;
mod worker;

use std::path::PathBuf;

fn main() -> eframe::Result {
    let initial_path = std::env::args_os().nth(1).map(PathBuf::from);

    eframe::run_native(
        "aftersight",
        eframe::NativeOptions { viewport: shell::viewport_builder(), ..Default::default() },
        Box::new(move |cc| Ok(Box::new(shell::Shell::new(cc, initial_path)))),
    )
}
