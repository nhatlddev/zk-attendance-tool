#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Desktop application: scan and trace ZKTeco attendance devices on the local network.

mod backend;
mod fonts;
mod i18n;
mod state;
mod theme;
mod ui;

use eframe::egui;

fn main() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        vsync: true,
        multisampling: 0,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 880.0])
            .with_min_inner_size([1024.0, 640.0])
            .with_title("ZK Attendance Tool"),
        ..Default::default()
    };

    eframe::run_native(
        "zk-attendance-tool",
        options,
        Box::new(|cc| Ok(Box::new(state::AppState::new(cc)))),
    )
}
